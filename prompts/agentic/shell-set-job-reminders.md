Change a running job's progress reminders.

`job`
The job's id.

`reminders`   Min: {{minReminders}}
Seconds between progress system-reminders, counted from now. 0 turns off reminders. Unset keeps the current one.

`mute`
Regex to filter out noisy logs in reminders. Hidden lines are still consumed by the read cursor. "" unmutes.
Example: `\[Event\]|heartbeat`
