INSERT INTO execute_command_regex_disallowment
    (regex_command, disallowment)
VALUES
    ($$^nvm(\s+.*)?$$, FALSE);
