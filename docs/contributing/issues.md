# Issues

What to do is in
[GitHub issues](https://github.com/shikanime-studio/hakurei/issues). What the game
wants to become is in
[Order of work](../design/gdd.md#order-of-work).

## Write one

1. Look whether there is one already.
2. Say what is wrong or missing, and for whom.
3. List what has to be true at the end, as boxes to tick. Somebody else has to be
   able to check each one.
4. Add one label for the area, and one for the risk.

> **Caution:** Don't write a security problem in an issue: everybody can read it.
> Use [Report a vulnerability](https://github.com/shikanime-studio/hakurei/security/advisories/new).

## Labels

| Area             | What                                        |
| ---------------- | ------------------------------------------- |
| `area:core`      | progression, and the heart of the duels     |
| `area:combat`    | bosses, the AI, tactics                     |
| `area:content`   | the world, the story, playing together      |
| `area:retention` | new players, and reasons to come back       |
| `area:release`   | building, packaging, checks, releases       |
| `area:security`  | sign-in, encryption, who owns what          |

| Risk          | What                                                |
| ------------- | --------------------------------------------------- |
| `risk:low`    | it can only break what it changes                   |
| `risk:medium` | a person has to look at it before it is merged      |
| `risk:high`   | it can break much. Never merged by who wrote it     |

`good first issue` and `help wanted` are good ones to begin with.

## Close one

Close it when all its boxes are ticked, and name the pull request that did it. Look
whether it closed: GitHub doesn't always do it for you.

## Before a larger piece of work

Let the game be played first, by people or with
[hakurei-playtest](../../hakurei-playtest/README.md), and write down what was found.
It often changes what is most important.
