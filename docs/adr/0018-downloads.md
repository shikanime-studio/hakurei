# ADR-0018: How players get the game

Status: Proposed

Date: 2026-12-30

## Context

There was no way for a player to get the game, other than to build it. The
client was one program with every picture and font inside, 37 MB large. A new
picture meant building it again for each system, and downloading all of it.

The game server asks for a sign-in (ADR-0006), and the game itself should only
go to those who have one.

## Decision

**A launcher.** Players install `hakurei-launcher`, and it installs the game. It
brings itself up to date first, then the pictures and fonts, then the game, and
starts it. It compares the SHA-256 of what is installed with what the server
offers, so an older release that comes back is installed like a new one. Without
a connection it starts the game that is there.

**A download server.** `hakurei-downloads` serves one release from a folder in
its own image. It has no storage, no upload address and no secret. To put a
release out or take it back is to change its image, as for the game server.

**The same sign-in as the game.** The launcher and the installers are for
anyone. The game and its content need the ID token that the game server takes.
The launcher keeps the sign-in where the game looks for it, so players sign in
once.

**Art, fonts and sound are files beside the program.**
`hakurei-app/assets/content` is the folder, and `content.rs` reads it. The
launcher downloads the files whose hash changed and deletes those that are gone.
A picture that is missing is not drawn, and the game goes on.

**Story, zones, cards and rules stay in the program.** (Changed by ADR-0020: a
content pack brings its own.) They are less than 0.2
MB, and the server must have the same version of them. Only their text could be
split off without that problem.

**Programs are built only when they change.** The release workflow keeps the
builds under the hash of their sources. A new picture or a change of the server
uses the last builds again, so players don't download them again.

## Considered

- *Everything in one program*, compressed on the way. The least work, but each
  picture costs players 13 MB, and music would make it much worse.
- *All content apart, story and rules too.* New chapters without a new program.
  But all of it is Rust that the compiler checks, and the servers and the
  players would have to change to new rules at the same moment.
- *Object storage or GitHub Releases for the files.* The files fit in the image
  for now. With music they may not, and then `hakurei-downloads` can take them
  from a bucket. GitHub can't ask for the sign-in of the game.

## Consequences

- Art that must not be in this public repository can be put on top of the
  server's image from elsewhere, as it reaches players only through the sign-in.
- The downloads carry no signature of a known developer. Windows warns about the
  installer. On macOS and Linux, a script that players paste into the terminal
  does the same job without a warning.
- macOS may ask players whether the game may use the sign-in that the launcher
  saved, and ask again after an update. Signed programs would not.
- No feature flag switches this off, unlike what ADR-0016 asks for: flags are
  asked by the game server, and the download server has nothing to switch. To
  close it, take it off the cluster.
