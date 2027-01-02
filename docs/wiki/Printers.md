# Printers

Phase 1 adds printer profiles, connection testing, and live status for Bambu Lab A1 (LAN MQTT) and Moonraker. Remote print control lands in later updates. Profiles are stored in `%APPDATA%\3D File Library\printers.json`. Access codes and API keys are stored only in **Windows Credential Manager**, not in the library database or backup.

Open **View → Printers…** to add, edit, or remove printers. While the window is visible, the sidebar **Printers** list refreshes status automatically; use **Refresh** on that list to query the printers immediately.

## Bambu Lab A1 (LAN MQTT)

You need **LAN Mode** (LAN Only Mode) on the printer. Phase 1 does not require Developer Mode; that is only needed later for remote start and upload.

### On the printer

1. Connect the A1 to your Wi‑Fi (or Ethernet, if you use it).
2. Open **Settings → WLAN → LAN Only Mode** and turn **LAN Only Mode** on.  
   While LAN Only Mode is on, Bambu Cloud and Bambu Handy cannot control the printer over the internet.
3. Note the **Access code** shown on the printer (or in Bambu Studio device info when LAN Mode is enabled).
4. Note the printer **serial number** exactly as printed (case matters for MQTT topics).

Optional for a later release (remote print/upload): after LAN Only Mode is on, enable **Developer Mode** under the same WLAN / LAN settings. See [Bambu Developer Mode](https://wiki.bambulab.com/en/knowledge-sharing/enable-developer-mode).

### In 3D File Library

1. **View → Printers… → Add Bambu A1…**
2. **Name** — any label you like (for example `A1 bench`).
3. **Host or IP** — the printer’s LAN address (from your router, Bambu Studio, or the printer’s network screen).
4. **Serial number** — exact serial from the printer label or settings.
5. **MQTT port** — `8883` unless you changed it.
6. **Access code or API key** — the LAN access code from the printer. Click **Save** or **Test connection**.

**Test connection** opens MQTT TLS on port **8883**, subscribes to `device/<serial>/report`, and sends `pushall`. The first successful connection pins the printer certificate fingerprint in `printers.json`. Live status then appears in the sidebar **Printers** list.

### Troubleshooting (A1)

| Symptom | What to check |
| --- | --- |
| Cannot connect / port closed | LAN Only Mode off, wrong IP, or PC and printer on different subnets |
| Test passes but no live status | Serial typo (wrong case), firewall blocking 8883, or MQTT blocked |
| Remote start disabled later | Developer Mode off on firmware that enforces Authorization Control |

## Elegoo Centauri Carbon (custom Klipper + Moonraker)

This applies only if you replaced stock firmware with **Klipper** and run **Moonraker** on the printer or a host on the LAN. Stock Elegoo LAN software is not supported.

### On the printer / host

1. Confirm Moonraker listens on the LAN (default **`http://<ip>:7125`**), not only on `127.0.0.1`.
2. In `moonraker.conf`, allow your Windows PC:

**Option A — trusted client (no API key on the LAN)**

```ini
[authorization]
trusted_clients:
  192.168.1.0/24
  # Or your PC’s exact IP, e.g. 192.168.1.42
```

Restart Moonraker after editing.

**Option B — API key**

1. In Moonraker’s config or UI, create an API key (or use the key in `moonraker.conf` if you set one).
2. Keep the key secret; paste it only into 3D File Library’s printer dialog (Credential Manager).

If the PC is not trusted, Moonraker expects `X-Api-Key` on HTTP and during WebSocket `server.connection.identify`.

3. Confirm Klipper is running: open `http://<ip>:7125/printer/info` in a browser on the same PC. You should see Klippy state `ready` (or a clear error you need to fix on the printer).

### In 3D File Library

1. **View → Printers… → Add Moonraker…**
2. **Name** — any label (for example `Centauri`).
3. **Host or IP** — Moonraker host (printer or Raspberry Pi on the LAN).
4. **Moonraker port** — `7125` unless you changed it.
5. **Access code or API key** — Moonraker API key if you use key auth; leave blank if your PC is in `trusted_clients`.
6. **Test connection**.

**Test connection** calls Moonraker `GET /server/info` and `GET /printer/info` (with `X-Api-Key` when a key is saved). Live WebSocket status starts after the printer profile is saved.

### Troubleshooting (Moonraker)

| Symptom | What to check |
| --- | --- |
| Connection refused | Moonraker not running, wrong IP/port, or bound to localhost only |
| 401 / unauthorized | PC not in `trusted_clients` and no API key saved in the app |
| Klippy `shutdown` or `error` | Fix Klipper on the device before expecting print status |

## Backup and restore

Library backup copies `printers.json` with non-secret fields. **Credential Manager entries do not travel with the backup.** After restore on another PC, open **Printers…** and re-enter each access code or API key.

## Related

- Planning spec: `docs/plans/SPEC-printer-integration.md` in the repository.
- Micro Swiss HF 0.4 mm nozzle: optional notes in the printer profile only; it does not change LAN setup.