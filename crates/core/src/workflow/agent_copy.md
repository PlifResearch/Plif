Your working directory is your own copy of the project, on the branch {branch}. It was made from the project folder as it was when you started, with the user's unsaved changes.{before}
- Stay inside it and use relative paths. The project folder and the copies of other agents are out of reach for your file tools and commands.
- What Git ignores is not there: installed packages, build output, .env files. Install or build only what your check needs, one heavy job at a time, because the user and the other agents share this computer.
- Leave the changes in the files. Plif saves them on your branch, and the main conversation reads the diff and merges it. Commits, other branches, stash, pushes and shared Git settings are not for you.
