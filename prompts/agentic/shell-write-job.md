Send text to a job's stdin.

`job`
The job's id.

`text`
Text to send. Does not auto-send line feeds. Send `\n` when needed.

`end`
Close stdin after sending.

`wait`   Default: {{wait}}   Max: {{maxWait}}
Seconds to wait for the job to end after sending.

`output` is the lines since the last read.
