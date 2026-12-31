# Check clipboard transfers on Ubuntu

Open two disposable folders in Amba and GNOME Files. Put a fresh sample photo in the source folder for each check. Keep both apps open and paste into the destination with **Ctrl+V**.

| Action | Expected result |
| --- | --- |
| Copy between Amba and Files in either direction | Both folders contain the photo. |
| Cut in Amba and paste in Files or another Amba folder | The original stays in place until the paste succeeds. Only the destination contains the photo afterward. |
| Cut in Files and paste in Amba | Amba leaves the original in place. If Files provides a readable file list, Amba copies the photo. |

After a successful move, paste again and check for duplicates or missing-source errors. If a check fails, include the Ubuntu version, desktop session type, transfer direction and status message in the [release report](local-release.md#record-the-result).
