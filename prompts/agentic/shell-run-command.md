Run a {{shell}} command as a job.

Waits up to `wait` seconds for it to end: default {{wait}}, at most {{maxWait}}.
Still running then: it keeps running, and a reminder reports its end.
`output` is its last lines. `read_job` reads any line.
Stdin stays open until `write_job` sends `end`.
