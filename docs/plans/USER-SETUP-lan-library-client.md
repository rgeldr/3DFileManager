# LAN library client — setup

Use the **same** 3D File Library installer on a second Windows PC to browse, upload, and edit tags, Creator, and print status on a library that lives on another PC on your home network or VPN.

## Host PC

1. Open **3D File Library** and set your library folder as usual.
2. Use **File → Share library on local network…** and turn sharing on.
3. Note the IPv4 addresses shown (home LAN and VPN). Clients use port **17341**.
4. When a client connects, choose **Allow** in the prompt. No code to type.
5. Keep the app **open** while others use the library. Quitting stops sharing.

### Windows Firewall

The first time sharing listens on the network, Windows may ask to allow **3D File Library**.

- Allow **Private** networks for home Ethernet or Wi‑Fi.
- If a VPN client cannot connect, the VPN adapter is often classified as **Public**. Either allow the app on that profile or set that VPN network to **Private**.
- Do not turn off the firewall.

Traffic is **HTTP** (not encrypted). Anyone on the LAN or VPN who can capture traffic could read files and credentials. Only use networks you trust.

## Client PC

1. Install the app from the same installer.
2. Use **File → Connect to library on network…**
3. Pick a discovered host or enter the host IPv4 from the share panel (including VPN).
4. On the host, click **Allow** when prompted.
5. Use the library normally: upload, tags, Creator, print queue. Deletes, renames, moves, rescans, and library-folder changes stay on the host.

### Upload limit

Each file uploaded from a client is limited to **2 GiB** by default.

### Disconnect

Use **File → Disconnect from network library** or close the connection from the connect dialog. Use **Clear remote cache** on the client if you need to reclaim disk space under `%APPDATA%\\3D File Library\\remote-cache\\`.

## VPN

VPN clients are supported when they can reach the host’s VPN IPv4. Discovery may not work across VPN; typing the host address from the share panel is normal.