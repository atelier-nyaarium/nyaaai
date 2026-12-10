Read a job's status and recent output since last read.

`job`
The job's id.

`offset`
If unset, will follow the last read cursor. Set to peek backwards.

`limit`   Default: {{limit}}
Number of lines to read. Call read again if limit hit.

`pattern`
Regex to show only the matching lines. `matches` counts them. Hidden lines are still consumed by the read cursor.

`wait`   Default: 0   Max: {{maxWait}}
Seconds to wait for the job to end before reading.

Past 1 MiB, the oldest lines are dropped. `dropped` counts them.
