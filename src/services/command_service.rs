use crate::config::project_ssh::ProjectSshConfig;
use crate::services::ssh_service;
use regex::Regex;
use sqlx::PgPool;

const MAX_COMMAND_LENGTH: usize = 2_000;

const ALLOWED_COMMAND_PATTERNS: &[&str] = &[
    r"^(pwd|whoami|hostname|date|uname( -[a-zA-Z]+)?|ls( -[A-Za-z]+)?( [A-Za-z0-9_./-]+)?)$",
    r"^git (status|diff|log)( --(short|stat|oneline|all|graph|decorate)| -[a-zA-Z]+)*$",
    r"^cargo (check|test|fmt)( --(all-targets|all-features|workspace|locked|offline|check))*$",
];

pub async fn execute_command(
    pool: &PgPool,
    project_config: &ProjectSshConfig,
    session_id: &str,
    project_name: &str,
    command_text: &str,
) -> Result<String, String> {
    let command_text = command_text.trim();

    if command_text.is_empty() {
        return Err("command_text tidak boleh kosong".to_string());
    }

    if command_text.len() > MAX_COMMAND_LENGTH {
        return Err("command_text terlalu panjang".to_string());
    }

    validate_allowlist(command_text)?;
    validate_command_paths(command_text)?;
    validate_disallowment_rules(pool, command_text).await?;

    let mut transaction = pool
        .begin()
        .await
        .map_err(|error| format!("Gagal memulai transaksi command: {error}"))?;

    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind(session_id)
        .execute(&mut *transaction)
        .await
        .map_err(|error| format!("Gagal mengunci session command: {error}"))?;

    let existing = sqlx::query_as::<_, (String, String, bool, bool, String)>(
        "SELECT command_text, response_text_command, is_done, is_error, project_name
         FROM mcp_command
         WHERE session_id = $1
         FOR UPDATE",
    )
    .bind(session_id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(|error| format!("Gagal membaca status command: {error}"))?;

    if let Some((saved_command, saved_response, is_done, saved_error, saved_project)) = existing {
        if !is_done {
            transaction
                .commit()
                .await
                .map_err(|error| format!("Gagal menutup transaksi: {error}"))?;
            return Err("Command untuk session ini masih berjalan".to_string());
        }

        if saved_command == command_text && saved_project == project_name {
            transaction
                .commit()
                .await
                .map_err(|error| format!("Gagal menutup transaksi: {error}"))?;
            return if saved_error {
                Err(saved_response)
            } else {
                Ok(saved_response)
            };
        }

        sqlx::query(
            "UPDATE mcp_command
             SET project_name = $2,
                 command_text = $3,
                 response_text_command = '',
                 created_at = NOW(),
                 is_done = FALSE,
                 is_error = FALSE
             WHERE session_id = $1",
        )
        .bind(session_id)
        .bind(project_name)
        .bind(command_text)
        .execute(&mut *transaction)
        .await
        .map_err(|error| format!("Gagal memperbarui status command: {error}"))?;
    } else {
        sqlx::query(
            "INSERT INTO mcp_command
                (session_id, project_name, command_text, response_text_command, is_done, is_error)
             VALUES ($1, $2, $3, '', FALSE, FALSE)",
        )
        .bind(session_id)
        .bind(project_name)
        .bind(command_text)
        .execute(&mut *transaction)
        .await
        .map_err(|error| format!("Gagal menyimpan command: {error}"))?;
    }

    transaction
        .commit()
        .await
        .map_err(|error| format!("Gagal menyimpan transaksi command: {error}"))?;

    let config = project_config.clone();
    let command = command_text.to_string();

    let execution =
        tokio::task::spawn_blocking(move || ssh_service::execute_command(&config, &command)).await;

    let (response_text, execution_error) = match execution {
        Ok(Ok(output)) => (output, None),
        Ok(Err(error)) => (error.clone(), Some(error)),
        Err(error) => {
            let message = format!("SSH command task gagal: {error}");
            (message.clone(), Some(message))
        }
    };

    sqlx::query(
        "UPDATE mcp_command
         SET response_text_command = $2,
             is_done = TRUE,
             is_error = $3
         WHERE session_id = $1",
    )
    .bind(session_id)
    .bind(&response_text)
    .bind(execution_error.is_some())
    .execute(pool)
    .await
    .map_err(|error| format!("Gagal menyimpan hasil command: {error}"))?;

    if let Some(error) = execution_error {
        return Err(error);
    }

    Ok(response_text)
}

fn validate_command_paths(command_text: &str) -> Result<(), String> {
    for token in command_text.split_whitespace() {
        if token.starts_with('/')
            || token.contains('\\')
            || token.split('/').any(|segment| segment == "..")
            || token.contains(':')
        {
            return Err(
                "Disallowed syntax execute_command: path di luar project tidak diizinkan"
                    .to_string(),
            );
        }
    }

    Ok(())
}

fn validate_allowlist(command_text: &str) -> Result<(), String> {
    let allowed = ALLOWED_COMMAND_PATTERNS.iter().any(|pattern| {
        Regex::new(pattern)
            .map(|regex| regex.is_match(command_text))
            .unwrap_or(false)
    });

    if !allowed {
        return Err(
            "Disallowed syntax execute_command: command tidak termasuk allowlist".to_string(),
        );
    }

    Ok(())
}

async fn validate_disallowment_rules(pool: &PgPool, command_text: &str) -> Result<(), String> {
    let patterns = sqlx::query_as::<_, (String,)>(
        "SELECT regex_command
         FROM execute_command_regex_disallowment
         WHERE disallowment = TRUE",
    )
    .fetch_all(pool)
    .await
    .map_err(|error| format!("Gagal membaca aturan command: {error}"))?;

    for (pattern,) in patterns {
        let regex = Regex::new(&pattern)
            .map_err(|_| "Konfigurasi regex disallowment tidak valid".to_string())?;

        if regex.is_match(command_text) {
            return Err("Disallowed syntax execute_command".to_string());
        }
    }

    Ok(())
}
#[cfg(test)]
mod tests {
    use super::{validate_allowlist, validate_command_paths};

    #[test]
    fn allows_basic_development_commands() {
        assert!(validate_allowlist("pwd").is_ok());
        assert!(validate_allowlist("git status").is_ok());
        assert!(validate_allowlist("cargo check").is_ok());
        assert!(validate_allowlist("cargo fmt --check").is_ok());
    }

    #[test]
    fn rejects_shell_operators_and_unknown_commands() {
        assert!(validate_allowlist("pwd && whoami").is_err());
        assert!(validate_allowlist("rm -rf .").is_err());
        assert!(validate_allowlist("python script.py").is_err());
    }

    #[test]
    fn rejects_paths_outside_project() {
        assert!(validate_command_paths("ls ../").is_err());
        assert!(validate_command_paths("ls /etc").is_err());
        assert!(validate_command_paths("ls src/main.rs").is_ok());
    }
}
