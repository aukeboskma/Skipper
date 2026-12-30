# An environment and a git repository

Link an [environment](omgevingen.md) to a git repository, see what differs, and pull in what you choose:
*Engineering > Git* (`/repository`). Every environment has its own link. Skipper only reads: it never writes to
the repository.

![The differences between git and an environment](images/repository.png)

## Linking

1. Give the address, and if you want a branch and a folder. Without them it is the main branch and everything in it.
2. **SSH** (`git@git.example.com:team/plant.git`): Skipper makes a key when you save. Add the public key that it
   shows to the repository as a deploy key, read-only.
   **https**: give a token or a password, if the repository needs one.
3. Choose **Compare**.

The server that runs the environment fetches from git, so that is the one that must reach the git server. With an
[engineering server](ontwikkelserver.md) that is `ide-1`. The [git server of Skipper](git-server.md) works with its
`https` address; its certificate is trusted already.

## Files that count

All `.json` files in the folder and below it, in one of the formats that Skipper imports:

```json
{"templates": [], "instances": [], "devices": []}
{"documents": [{"kind": "display", "name": "Tank 1", "doc": {}}]}
{"text_lists": [{"name": "Conditions", "texts": {"12": {"en": "Tank is empty"}}}]}
```

How they are divided over files does not matter. Other JSON files are skipped, and the page names them. One broken
file stops the comparison: leaving it out would make what is in it look removed. Lines of the I/O list are not
compared. The [copy that Skipper keeps on `git-1`](git-server.md) is made for reading and has another format, so it
cannot be pulled.

## The differences

| Difference | Meaning | Ticked by itself |
|---|---|---|
| New | In git, not here yet | yes |
| Changed in git | Changed in git, not here | yes |
| Changed on both sides | Pulling replaces the change made here | no |
| Different | They have never been the same, so it is not known who changed it | no |
| Changed here | Pulling undoes the change made here | no |
| Deleted here | Still in git | no |
| Gone from git | It was in git; pulling removes it here too | no |
| Only here | Never been in git; pulling leaves it alone | not possible |

Skipper knows who changed something because it remembers what was the same at an earlier comparison. Versions are not
compared: every environment counts for itself. Passwords of devices are not compared either, and stay as they are here.

## Pulling

Only in a **simulation**. Any other environment can compare, but the server refuses to pull: what is in a repository
was not tried here yet and must not reach a PLC by one wrong click.

- You get what you ticked, from the commit on the screen. What it needs and is not here yet comes along: the areas
  above an object, its template and PLC, the [text lists](text-lists.md) of a template, and the symbols on a display.
- Objects are saved together or not at all. Displays follow, a few at a time and symbols first, and are released to
  operators at once.
- Nothing is overwritten that somebody changed after you compared, has checked out, or has in a
  [package](packages.md).
- Everything gets a new version with the commit in its comment, so the history of an object shows where it came from.
- **then deploy** deploys everything that is configured, as *Deploy all* does.

## Technical

- `src/repository.rs`; `repository_link` and `repository_known` in the configuration database. They are not copied to a
  new environment.
- The password and the private key are stored encrypted, like the one of [the mail server](mail.md). A password is only used for the server and
  user that it was given for.
- The first connection with an SSH server remembers its key. When that changes, saving the link again accepts the
  new one.
- The commit is fetched to `/var/lib/skipper/repository` (or in the folder of the environment) without a working copy.
  Links in it are not followed and nothing in it is run.
- Reading files and saving displays uses all cores but one, up to eight (`src/repository/parallel.rs`).
