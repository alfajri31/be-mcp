INSERT INTO execute_command_regex_disallowment
    (regex_command, disallowment)
VALUES
    ($$^npm(\s+.*)?$$, FALSE),
    ($$^node(\s+.*)?$$, FALSE);
