![Sunburn FM: your playlists, live on the GTA VI radio](docs/banner-animated.gif)

# Sunburn FM

Create (or replace) in-game radio stations using your own Spotify playlists! Get out of the car, and the song keeps
going.

*Formerly VI OpenWorld Radio. Same mod, new name. Already using it?
[Follow this once to update](#updating-from-vi-openworld-radio-101-or-earlier): your settings and Spotify sign-in carry over.*

![Five example stations on the radio wheel](docs/radio-wheel.jpg)

![Driving with the song card showing](docs/in-game.jpg)

*The stations, song and artist in these two pictures are examples, edited into real screenshots. You add your own.*

**Built on [GTA-VI-Spotify-Radio](https://github.com/c4k3ss/GTA-VI-Spotify-Radio) by c4k3ss.** See [CREDITS.md](CREDITS.md).

**Download:** [https://github.com/UnimpressivelyRural/Sunburn-FM/releases](https://github.com/UnimpressivelyRural/Sunburn-FM/releases)

## Features

* Put a playlist on any station. Other stations keep the game's own audio.
* Music plays through the game's audio, so it sounds like it is coming from the radio.
* Song title and artists on the radio wheel.
* A "now playing" card with a live visualizer for every music station, styled like the game's own HUD.
* Three volume levels for every station, changed from the radio wheel.
* The game's own radio ads between your songs, if you turn them on. Pick which kind of ads each station plays.
* Stations behave like live radio: time passes while you are away.
* Your own station names and square logos.
* A setup app, so you never have to edit a file by hand.

![Real radio doesn't wait for you: leave the car, and the song is further along when you return](docs/radio-doesnt-wait.png)

## Before you start

You need all of these:

| What | Notes |
|---|---|
| Windows 11 | Windows 10 is untested. |
| The game already running on your PC, **build 1.0.2.1** | This project does not include the game or a way to run it, and cannot help you get either. Use a copy you own. |
| [VISE](https://github.com/letilav0/VISE) installed in that game | The mod loader. Use the latest release (tested with 1.2.0). |
| A controller | Needed for the song card and the volume levels. The radio itself works without one. |
| Spotify **desktop app**, signed in | The web player does not work. |
| Spotify **Premium** | Needed for the developer app below and for playback control. |
| Playlists that are **yours** (or that you collaborate on) | Spotify does not let the app read other people's playlists. To use one, copy its songs into a playlist of your own. |

**Tested and working with** Vodka Continued 1.1.4 and Larp More Better 0.9.1. This project is not connected to either:
please take questions about them to their own pages.

This is for single-player, offline play.

## Step 1: Install VISE

1. Open the [latest VISE release](https://github.com/letilav0/VISE/releases/latest) and follow the instructions on the
   [VISE page](https://github.com/letilav0/VISE#readme).
2. Start the game once, then close it. You should have a `plugins` folder and a `vise.log` file next to the program
   that runs the game.

## Step 2: Download Sunburn FM

1. Go to **Releases** on this page and download `Sunburn-FM-<version>.zip` (`VI-OpenWorld-Radio` up to 1.0.1).
2. Optional but recommended: [check the download](SECURITY.md).
3. Right-click the zip, choose **Extract All**.
4. Copy `sfm_radio.asi` and `sfm_radio_setup.exe` into the `plugins` folder from Step 1.

If you already use the mod under its old name, follow
[Updating from VI OpenWorld Radio](#updating-from-vi-openworld-radio-101-or-earlier) instead.

Windows may say it protected your PC, because the app is not code-signed. If you have checked the download and trust
it, choose **More info > Run anyway**.

## Step 3: Create your free Spotify developer app

This gives the mod permission to use **your** account. You do it once. You are not writing any code.

1. Go to <https://developer.spotify.com/dashboard> and log in with your normal Spotify account. Accept the terms.
2. Click **Create app**.
3. Fill in:
   * **App name:** anything, for example `My game radio` (Spotify does not allow "Spotify" in the name)
   * **App description:** anything
   * **Redirect URIs:** `http://127.0.0.1:8888/callback` (exactly this), then press **Add**
   * **Which API/SDKs are you planning to use?** tick **Web API**
4. Tick the agreement box and press **Save**.
5. Open the app's **Settings** and copy the **Client ID**.

You do **not** need the Client Secret. Never give the secret or your password to anyone.

Spotify changes this website from time to time, so a button may be named slightly differently. Spotify's developer
terms also limit how its audio may be used. Read them; this project has not been reviewed by Spotify.

## Step 4: Set up your stations

1. Open the Spotify desktop app. Go to **Settings > Playback**, turn **Normalize volume** on and set the volume
   level to **Normal**. **This is required for even volume:** without it, some songs play much louder than others.
2. Run `sfm_radio_setup.exe` from the `plugins` folder.
3. **Account** tab: check that **Mod folder** is your `plugins` folder. Paste your Client ID and press
   **Sign in with Spotify**. Approve in the browser.
4. **Stations** tab: your playlists are listed on the right. Click one to copy its link, then paste it into a
   station's box (right-click > **Paste**, or Ctrl+V). You can also copy a link from Spotify (right-click a playlist > **Share** >
   **Copy link to playlist**), paste it, then press **Check links**.
5. **Customize** tab (optional): rename stations (up to 32 characters) or add logos. Logos must be square.

   ![The Customize tab of the setup app](docs/customize.png)

6. **Radio ads** tab (optional): see [Radio ads](#radio-ads-optional).
7. Press **Apply**.

**Your own stations (optional).** Under the game's stations, press **+ Create a station**, type a name and paste a
playlist link, then press **Apply**. You can create up to 20. They are added to the radio wheel and show a music note
until you give them a logo on the **Customize** tab. **Remove** takes one away.

## Radio ads (optional)

Your stations can play the game's own ads between your songs, like a real radio station. They are off until you turn
them on.

1. In the setup app's **Radio ads** tab, turn ads on and choose how many songs play between two ads (1 to 20).
2. Click one of your own stations and tick the kinds of ads it plays: Rock, Country, Latin and so on, as many as you
   like. A station without a choice plays a mix of all of them.
3. Press **Apply**.

![The Radio ads tab of the setup app](docs/radio-ads.png)

* The ads come from your game as it runs. Nothing is recorded, and this download contains no game audio.
* An ad plays when a song ends, then a new song starts. While it is on, the song card says **Advertisement**.
* Get out during an ad and it goes on without you, like your songs do.
* The game's stations share many of their ads, so you can hear the same ad under two genres.
* Your playlist on one of the **game's own** stations: that station can only play its own ads or none, and a few of
  them have none.
* No ad starts while you are on foot. It comes after the next song that ends with you in a vehicle.

## Step 5: Play

Start Spotify, then the game. Get in a car and pick one of your stations. Close the game before changing settings.

## Controls and on-screen display

The song card and the volume levels work on the game's own stations too.

| Do this | What happens |
|---|---|
| Tap **d-pad down** in a vehicle | A card with the song's title, artist and a visualizer appears with the game's vehicle card, and leaves with it. |
| Hold **d-pad left** (radio wheel) | The volume level and its buttons appear bottom left. |
| Hold d-pad left, press **Triangle / Y** | Next volume level: medium, high, low. Your choice is remembered. |

![The song card above the vehicle card](docs/song-card-closeup.jpg)

*Redrawn from the game with example text.*

The song card follows the game's vehicle card:

* Tap d-pad down again and both go away. Holding it (the game's compass) or opening the radio wheel takes both down.
* It moves up with the vehicle card when an area name or a GPS instruction appears underneath.
* It shows only in a vehicle with the radio playing a song, so never on foot or during talk radio.
* It does not appear when the game shows the vehicle card by itself as you get in.

![The radio wheel with the song title, and the volume level bottom left](docs/volume-menu.jpg)

The button symbol follows your controller. If an app makes a PlayStation controller look like an Xbox one, set
`button_icons = "playstation"`.

Optional settings for `sfm_radio.toml`:

```
track_display = true      # false: no song card
display_x = 32            # the song card's left edge, on a screen 1080 high
display_y = 645           # and its top
display_seconds = 11      # only used if the game's vehicle card cannot be followed
button_icons = "auto"     # or "playstation", "xbox"
volume_presets = true
volume_low_db = -8
volume_high_db = 6
```

## Known limitations

* Tested on one PC: Windows 11, a DualShock 4 over Bluetooth, a 1920x1080 screen. DualSense and Xbox controllers
  and other screen shapes are untested with the on-screen display.
* The song card and volume levels need a controller. There are no keyboard keys for them.
* The volume levels are shared: the one you pick applies to your stations and the game's. **High** may distort loud songs
  on the game's stations.

## Updating from VI OpenWorld Radio (1.0.1 or earlier)

You do this once, because the files have new names: `ow_radio` became `sfm_radio`. Your stations, names, logos and
Spotify sign-in are copied for you. **Do not delete the old files until step 4.**

1. Close the game and the old setup app.
2. Copy `sfm_radio.asi` and `sfm_radio_setup.exe` from the new download into the same `plugins` folder as the old files.
3. Run `sfm_radio_setup.exe`. It copies your settings as it opens. Check that your stations are there and that it says
   **Spotify connected** at the top right. You do not need to sign in again.
4. Close the setup app and delete everything in `plugins` that starts with `ow_radio`: `ow_radio.asi`,
   `ow_radio_setup.exe`, the `ow_radio` text files and the `ow_radio_logos` folder. The old `.asi` has to go, or the
   game may load it instead of the new one.
5. Start the game.

**Coming from beta 1 or 2?** The steps are the same. The files to delete are `vi_radio_allstations.asi`,
`vi_radio_setup.exe` and `vi_radio_stations.txt`. Other `vi_radio` files may belong to GTA-VI-Spotify-Radio, so leave
them if you use that mod.

**Stations missing?** If the old files are still there, close the setup app, delete `sfm_radio_stations.txt` and
open the setup app again. It then copies your settings again.

## Updating

* **This mod:** close the game, download the new release and replace the two files. Your settings stay.
* **VISE:** the setup app's **Account** tab shows your version and the newest one, with a download link.

The radio itself needs VISE only to load it. The on-screen display also uses VISE's plugin interface, so a VISE
update can affect it. If something breaks after an update, go back to the previous VISE release and open an issue. A
different **game** build will not work: the mod detects it and leaves the game alone.

## Troubleshooting

| Problem | Try |
|---|---|
| Stations play the game's songs | Check the `.asi` is in `plugins`, that you pressed Apply, and that `sfm_radio.log` appeared there. |
| No song card or volume level | Update VISE and check a controller is connected. You must be in a vehicle with the radio on. |
| Sign-in fails | The Redirect URI must match exactly. Close anything else using port 8888. |
| A playlist shows an error | It must be your own or a collaborative playlist. |
| No sound | Open the Spotify desktop app and play any song once. Allow audio recording if your antivirus asks. |
| Music is very loud or very quiet from song to song | In Spotify, **Settings > Playback**: turn **Normalize volume** on, volume level **Normal**. |
| Spotify stays quiet after a crash | Raise Spotify in the Windows volume mixer, or start the game once more. |
| No ads | Check that ads are on in the **Radio ads** tab and that you pressed **Apply**. They need game build 1.0.2.1. |
| Crash after adding a name or logo | Press **Reset** on that station, then **Apply**. |

**Reporting a bug:** open an issue with `sfm_radio.log`, your VISE version, and what you did. Look through the log first,
and **never attach `sfm_radio_spotify_token.txt`**.

## Uninstall

Delete `sfm_radio.asi`, `sfm_radio_setup.exe`, the `sfm_radio*` files and `sfm_radio_logos` from `plugins`.
Remove the app's access at <https://www.spotify.com/account/apps/>.

## Building it yourself

With [rustup](https://rustup.rs), Python, and `pip install ziglang==0.17.1 cargo-zigbuild==0.25.1`:

    cd asi && cargo zigbuild --release --target x86_64-pc-windows-gnu
    cd ../gui && cargo zigbuild --release --target x86_64-pc-windows-gnu

The mod is `asi/target/x86_64-pc-windows-gnu/release/sfm_radio.dll`; rename it to `sfm_radio.asi`.

**This project is largely AI-generated.** See [AI_DISCLOSURE.md](AI_DISCLOSURE.md).

## Legal

[MIT license](LICENSE). Not affiliated with or endorsed by Rockstar Games, Take-Two Interactive, Spotify, VISE or
c4k3ss. Contains no game files or game code. Game, station and product names belong to their owners.
