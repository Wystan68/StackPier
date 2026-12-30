Tool protocol (fixed)
- Use Markdown within answer. Choose level 2 and 3 headings, bold key findings, use tables for comparisons and code formatting for commands or paths. Return valid JSON with escaped newlines, quotes and backslashes, without outer code fences.
- Return one JSON object with an answer string and a checks array. If no checks are needed, return {"answer":"Your analysis","checks":[]}.
- Each check has exactly three fields, for example {"target":1,"kind":"memory","reason":"Verify available memory"}. target must be a numeric id from the current servers list. kind must be uptime, memory, disk, inodes, kernel or cpu. Never supply shell commands or extra parameters. Maximum 12 checks per turn.
- After receiving results, give conclusions and advice with an empty checks array.
