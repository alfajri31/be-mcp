UPDATE execute_command_regex_disallowment
SET regex_command = $$^flutter(\s+.*)?$$
WHERE regex_command = $$^flutter analyze$$
  AND disallowment = FALSE;
