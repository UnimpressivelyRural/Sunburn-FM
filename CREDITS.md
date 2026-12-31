# Credits

## GTA-VI-Spotify-Radio by c4k3ss

Sunburn FM is built on [GTA-VI-Spotify-Radio](https://github.com/c4k3ss/GTA-VI-Spotify-Radio) by
**c4k3ss**, MIT license, starting from its commit `8eb1f3b`. The hard part comes from that project: playing Spotify
through the game's own audio, the hooks into the game, the song text on the radio wheel, the capture of Spotify's sound,
reading the controller, loudness matching, and the station icon code.

Every source file in `asi/src` says at the top whether it comes from that project unchanged, was modified, or is new.

Changes made here: playlists on the game's own stations (instead of one extra station), Spotify sign-in and playlist
playback, stations that keep "playing" while you are away, the game's own ads between songs, custom station names and logos, the setup app, the VISE
version check, and the removal of the original's self-updater.

c4k3ss does not maintain or endorse this project. Please report problems here, not there.

## Others

* [VI-Patch](https://github.com/ZiZc3/VI-Patch) by ZiZc3: the wave player method, credited by the original project.
* [VISE](https://github.com/letilav0/VISE) by letilav0: the mod loader. Not included here. Its notes on how the game orders
  stations, learned from ViceRadio by Ember-ReD, are used to keep added stations together.
* [GTA-6-Custom-Radio-Station](https://github.com/kunaiss/GTA-6-Custom-Radio-Station) by kunaiss had the game's own ads on a
  custom station first. The idea is theirs; none of its code or data is used here.
* [Barlow Condensed](https://github.com/jpt/barlow) by The Barlow Project Authors: the on-screen font, under the SIL Open
  Font License ([asi/FONT-LICENSE.txt](asi/FONT-LICENSE.txt), `FONT-LICENSE.txt` in the download).
* [Barlow](https://github.com/jpt/barlow) by The Barlow Project Authors and [Saira Condensed](https://github.com/Omnibus-Type/Saira)
  by The Saira Project Authors: the setup app's fonts, under the SIL Open Font License ([Barlow](gui/assets/Barlow-LICENSE.txt),
  [Saira Condensed](gui/assets/SairaCondensed-LICENSE.txt), both also in the download). The name in the pictures is set in
  [Dela Gothic One](https://github.com/syakuzen/DelaGothic), under the same license.
* Rust libraries: see [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt).
