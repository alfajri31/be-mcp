-- Blacklist shell utilities and commands that can inspect or manipulate
-- project files outside the dedicated MiniAgent file tools.
-- Deny rules take precedence over allowlist rules in command_service.rs.

INSERT INTO execute_command_regex_disallowment (regex_command, disallowment)
VALUES
    (
        $$(^|[[:space:]])(until|ls|ln|list|line|nl|cat|tac|less|more|head|tail|grep|egrep|fgrep|find|locate|whereis|which|type|command|source|eval|exec|xargs|tee|awk|sed|cut|sort|uniq|tr|wc|strings|file|stat|readlink|realpath|tree|du|df|cp|mv|touch|mkdir|rmdir|install|chmod|chown|basename|dirname|printenv|env|history)([[:space:]]|$)$$,
        TRUE
    );
