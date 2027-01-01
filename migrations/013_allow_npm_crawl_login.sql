-- Allow only the requested npm script explicitly.
INSERT INTO execute_command_regex_disallowment (regex_command, disallowment)
VALUES (
    $$^npm run crawl:login$$,
    FALSE
);
