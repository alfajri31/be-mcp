use crate::config::project_ssh::ProjectSshConfig;
use crate::services::ssh_service;
use regex::Regex;
use sqlx::PgPool;

const MAX_COMMAND_LENGTH: usize = 2_000;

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

    validate_command_paths(command_text)?;
    validate_command_rules(pool, command_text).await?;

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

    if let Some((_, _, is_done, _, _)) = existing {
        if !is_done {
            transaction
                .commit()
                .await
                .map_err(|error| format!("Gagal menutup transaksi: {error}"))?;
            return Err("Command untuk session ini masih berjalan".to_string());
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

async fn validate_command_rules(pool: &PgPool, command_text: &str) -> Result<(), String> {
    let rules = sqlx::query_as::<_, (String, bool)>(
        "SELECT regex_command, disallowment
         FROM execute_command_regex_disallowment",
    )
    .fetch_all(pool)
    .await
    .map_err(|error| format!("Gagal membaca aturan command: {error}"))?;

    validate_command_rules_from_rows(command_text, &rules)
}

fn validate_command_rules_from_rows(
    command_text: &str,
    rules: &[(String, bool)],
) -> Result<(), String> {
    let mut allowed = false;

    for (pattern, disallowment) in rules {
        let regex = Regex::new(pattern)
            .map_err(|_| format!("Konfigurasi regex command tidak valid pada aturan: {pattern}"))?;

        if regex.is_match(command_text) {
            if *disallowment {
                return Err("Disallowed syntax execute_command".to_string());
            }

            allowed = true;
        }
    }

    if !allowed {
        return Err(
            "Disallowed syntax execute_command: command tidak termasuk allowlist".to_string(),
        );
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{validate_command_paths, validate_command_rules_from_rows};

    fn rules() -> Vec<(String, bool)> {
        vec![
            (r"^(pwd|whoami|hostname|date|uname( -[a-zA-Z]+)?|ls( -[A-Za-z]+)?( [A-Za-z0-9_./-]+)?)$".to_string(), false),
            (r"^git (status|diff|log)( --(short|stat|oneline|all|graph|decorate)| -[a-zA-Z]+)*$".to_string(), false),
            (r"^cargo (check|test|fmt)( --(all-targets|all-features|workspace|locked|offline|check))*$".to_string(), false),
            (r"^flutter analyze$".to_string(), false),
            (r"[;&|<>\x60$()\r\n]".to_string(), true),
            (r"(^|\s)(rm|sudo|su|shutdown|reboot|mkfs|dd|chmod|chown|curl|wget|powershell|cmd\.exe|bash|sh)(\s|$)".to_string(), true),
        ]
    }

    #[test]
    fn allows_database_allowlist_commands() {
        let rules = rules();
        assert!(validate_command_rules_from_rows("pwd", &rules).is_ok());
        assert!(validate_command_rules_from_rows("git status", &rules).is_ok());
        assert!(validate_command_rules_from_rows("cargo check", &rules).is_ok());
        assert!(validate_command_rules_from_rows("flutter analyze", &rules).is_ok());
    }

    #[test]
    fn rejects_unknown_and_disallowed_commands() {
        let rules = rules();
        assert!(validate_command_rules_from_rows("python script.py", &rules).is_err());
        assert!(validate_command_rules_from_rows("rm -rf .", &rules).is_err());
        assert!(validate_command_rules_from_rows("pwd && whoami", &rules).is_err());
    }

    #[test]
    fn rejects_paths_outside_project() {
        assert!(validate_command_paths("ls ../").is_err());
        assert!(validate_command_paths("ls /etc").is_err());
        assert!(validate_command_paths("ls src/main.rs").is_ok());
    }
}
