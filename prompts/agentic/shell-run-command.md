Run a {{shell}} command as a background job.

`command`
The command line.

`cwd`   Default: the root
Folder to run in.

`wait`   Default: {{wait}}   Max: {{maxWait}}
Seconds to wait for the command, instead of backgrounding it. Good for short commands like git. If the command reads stdin (like `grep foo` with no file), the wait does not end it, and it stays a background job until `write_job` sends `end`.

`reminders`   Default: {{reminders}}   Min: {{minReminders}}
Seconds between progress system-reminders. 0 turns off reminders.

`mute`
Regex to filter out noisy logs in reminders. Hidden lines are still consumed by the read cursor.
Example: `\[Event\]|heartbeat`

Jobs post progress system-reminders with recent `output`. Stop jobs you no longer need with `stop_job`.
