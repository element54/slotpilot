# Backup and restore

## Automatic backups

The service also backs up by itself, every day at 3:00 unless set otherwise on the backup page: into `backups` in the data folder, or into a folder of your choice such as a USB stick or a network drive the system has mounted (`/mnt/nas`, `E:\Backup`, `\\nas\backup`; SlotPilot does not connect to network drives itself). It never backs up during a run, catches up on a backup missed while the computer was off at the next start, keeps the newest 10 of its own backups (`slotpilot-auto-<time>.zip`) and deletes nothing else. Race control shows a notice when the last automatic backup failed, e.g. because the USB stick was not plugged in, or is more than 7 days old. The system service on Linux may only write to its data folder; for another folder, allow it with `sudo systemctl edit slotpilot` and the lines `[Service]` and `ReadWritePaths=/mnt/nas`.
