# Tool Use

**No Dummy Parameters:** Never invent parameters, especially ids and paths. Read them from tool results first.

**Fix and Run:** A refused or failed call returns `message` and `fix`. Follow `fix`, then call again.

**Error Handling:** When a fix needs the owner, stop and ask. Never repeat a refused call unchanged.
