# The texts of the Lab (lot L-10, docs/lab.md), in English.

lab-name = Lab
lab-tagline = Everything to develop, already in place
lab-minimize = Minimize
lab-maximize = Maximize
lab-close = Close
lab-containers = Containers
lab-containers-line = Your projects' containers, running or stopped.
lab-docker = Docker
lab-docker-reading = Reading Docker…
lab-engine-running = Running
lab-engine-absent = Not installed
lab-engine-stopped = Stopped
lab-engine-denied = No access
lab-docker-absent = Docker is not installed
lab-docker-absent-line = Add the Development module in Control Room, on the Modules page: it installs Docker, git and the build tools.
lab-docker-stopped = Docker is stopped
lab-docker-stopped-line = Starting it asks for an administrator's password.
lab-docker-denied = Your account has no access to Docker
lab-docker-denied-line = It is not in the docker group. An administrator can add it with "sudo gpasswd -a { $user } docker"; then log out and log back in.
lab-start-docker = Start Docker
lab-starting = Starting…
lab-start-refused = Docker did not start. Try again in a moment.

# The containers (lot L-11).
lab-refresh = Refresh
lab-no-container = No container yet. Those you create with "docker run" or "docker compose up" show here.
lab-running-since = Running for { $duration }
lab-seconds = { $count } s
lab-minutes = { $count } min
lab-hours = { $count } h
lab-days = { $count ->
    [one] 1 day
   *[other] { $count } days
}
lab-container-running = Running
lab-container-paused = Paused
lab-container-restarting = Restarting
lab-container-exited = Stopped
lab-container-created = Created
lab-container-other = Unknown state
lab-start = Start
lab-stop = Stop
lab-restart = Restart
lab-logs = Logs
lab-working = Working…
lab-failed-gone = This container no longer exists.
lab-failed-refused = Docker refused: { $message }
lab-failed-silent = Docker did not answer in time. Try again in a moment.
lab-logs-title = Logs of { $name }
lab-logs-line = The last { $count } lines of its output.
lab-logs-reading = Reading the logs…
lab-logs-empty = This container has not written anything yet.
lab-back = Back
lab-follow = Follow
