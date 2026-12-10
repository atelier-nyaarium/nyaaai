Send text to the stdin of a job run with `interactive`.

`text` is sent as written. End a line with a line feed.
`end` ends its input.
Then waits up to `wait` seconds for the job to end: default {{wait}}, at most {{maxWait}}.
`output` is what came after.
