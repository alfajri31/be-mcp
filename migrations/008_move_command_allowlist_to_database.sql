INSERT INTO execute_command_regex_disallowment (regex_command, disallowment)
VALUES
    ($$^(pwd|whoami|hostname|date|uname( -[a-zA-Z]+)?|ls( -[A-Za-z]+)?( [A-Za-z0-9_./-]+)?)$$, FALSE),
    ($$^git (status|diff|log)( --(short|stat|oneline|all|graph|decorate)| -[a-zA-Z]+)*$$, FALSE),
    ($$^cargo (check|test|fmt)( --(all-targets|all-features|workspace|locked|offline|check))*$$, FALSE),
    ($$^flutter analyze$$, FALSE);
