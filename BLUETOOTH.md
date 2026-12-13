# Remember a ZMK keyboard on Windows

This development branch adds an optional, read-only overlay for one paired Bluetooth keyboard. The keyboard needs the normal KeyPeek firmware with Raw HID key and layer notifications. Studio locking can stay on.

## First launch

1. Use a normal Bluetooth connection in KeyPeek. Unlock Studio on the keyboard and connect. Check the layout before saving.
2. In Settings, choose **Remember this Bluetooth keyboard**. This saves a snapshot of your bindings and layout, together with the Bluetooth device identity, in your Windows local app data.
3. Quit the app from its tray menu and reopen it. It starts quietly and waits for the saved keyboard. Windows handles Bluetooth pairing. KeyPeek retries about every three seconds while waiting, including after five failed attempts.
4. Use the tray icon to reopen Settings. **Cancel** stops waiting and **Disconnect** ends the session. Neither action starts a new attempt until you connect manually or reopen the app. **Forget** removes the snapshot and turns off automatic connection.

## After a layout change

Disconnect the read-only overlay. Unlock the keyboard, connect normally and choose **Replace saved overlay with this layout**. Editing always uses a live Studio connection. The saved overlay never requests an unlock or writes to the board.

The file is local to this PC at `%LOCALAPPDATA%\srwi\KeyPeek\data\ble-overlay-v1.json`. Keep it private. It stores the layout and device identity. It contains no typing history. If the cache cannot be loaded, Settings opens for manual connection.

## Show the overlay while typing

Under **Overlay Appearance**, turn on **Layer 0 → Show on any keypress**. Each physical press on the base layer, including Escape, shows the overlay immediately and restarts **Display duration**. Choose a positive duration for automatic hiding or ∞ to keep it visible. Keep **Layer 0** selected under **Theme**. The option starts off for new and existing users. Anyone watching the screen can see highlights, including when you type a password.

While waiting for a saved keyboard, closing Settings with × leaves the app in the tray and keeps automatic connection active. Use **Quit** from the tray menu to exit.

## Test plan

Test an ordinary start without saved settings, a start with the keyboard powered off for several minutes, power cycling, sleep and wake, and manual Cancel, Disconnect and Forget. Check that another board with the same VID and PID is ignored. Confirm the live editor still requires an unlock. Compare all layers after refreshing a changed keymap.

The design builds on the discussion in [#25](https://github.com/srwi/keypeek/issues/25), [dan-dr's saved connections](https://github.com/dan-dr/keypeek/tree/feat/auto-connect-settings) and [srwi's auto-connect prototype](https://github.com/srwi/keypeek/tree/auto-connect). This implementation uses the current connection manager. It is limited to Windows and one ZMK BLE profile.
