Read a job's output by line, with its status.

Without `offset`: the last lines. `limit` defaults to {{lines}}.
`pattern` keeps the lines it matches. `matches` counts them.
`wait` waits that many seconds for the job to end first, at most {{maxWait}}.
`dropped` counts the first lines, which the job no longer keeps.
