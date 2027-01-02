# Accessibility

What the European rules ask of the client, what it does, and what is missing.
This is not legal advice, and the game does not claim to conform to a standard.

## Which rules apply

- **The European Accessibility Act** (Directive (EU) 2019/882) applies since 28
  June 2025 to a list of products and services. Games are not on it. Selling to
  consumers online is, so a shop for the game would be. A service of a
  microenterprise (fewer than 10 people and at most EUR 2 million a year) is
  exempt.
  [Overview for the games industry](https://www.taylorwessing.com/en/insights-and-events/insights/2025/03/accessibility-in-the-gaming-industry).
- **EN 301 549** is the standard behind the act. Chapter 11 is about software
  that is not a web page, and takes most of its rules from WCAG, level AA.
  Version 4.1.1 (September 2026) uses WCAG 2.2. When this was written, on 1
  January 2027, the Official Journal still named the version before it.

So nothing obliges the game today. We follow chapter 11 as the goal anyway. Look
again before the game sells anything, or when the chat becomes a service of its
own.

## What the client does

| Rule (WCAG)                          | In the client                                                                                                      |
| ------------------------------------ | ------------------------------------------------------------------------------------------------------------------ |
| Colour is never the only cue (1.4.1) | Sides have marks of their own, danger is hatched, reachable cells have a dot or a frame, map marks differ in shape |
| Contrast (1.4.3, 1.4.11)             | Text 4.5:1, controls and marks 3:1, in both themes. Tests in `theme.rs` check every pair and every region          |
| Larger text (1.4.4)                  | 90 to 200 % in the menu. Above 130 % the screens change their layout, and windows scroll                           |
| Keyboard (2.1.1, 2.1.2)              | Everything works without a mouse: see below. Tab stays in an open window, and Esc closes it                        |
| Shortcuts of one letter (2.1.4)      | Can be switched off in the menu                                                                                    |
| Time (2.2.1)                         | A duel alone has no limit. With other players a turn has 60 seconds, which is an exception for real time           |
| Movement (2.2.2, 2.3.3)              | "Less" in the menu stops petals, swaying and bullets                                                               |
| Focus (2.4.3, 2.4.7, 2.4.11)         | A ring in the accent colour, and a window scrolls to what has the focus                                            |
| Names, roles and state (4.1.2)       | Every control has them, and the land and the board describe where the player is                                    |

## Keys

Tab and Shift+Tab go through the controls, Enter or Space presses one. In the
land the arrow keys walk. The list of places on the map walks far away. In a
duel the arrow keys move a cursor over the cells, and Enter walks there or casts
the chosen card.

## What is missing

- **Nobody who uses a screen reader has tried it.** The tree of names was read
  with the accessibility bus of Linux. VoiceOver, Narrator and NVDA are
  untested.
- **Nothing is announced by itself** (4.1.3). gpui has no live regions, so news
  in the chat or a hit in a duel is read only when the reader goes there.
- **The computer's setting for less movement is not read.** gpui does not pass
  it on, so the menu has its own.
- **Keys can't be changed**, and there is no support for controllers.
- The game has no sound yet. Sound will need subtitles and its own volume.

## When you add a screen

- Use `theme::primary`, `secondary`, `choice`, `row` or `pressable`. They bring
  the role, the name, the focus ring and the tab stop.
- Take colours from `theme`, never a number. A new colour joins its tests.
- Measure in `theme::u`, and look at the screen at 200 %, in both themes.
- Do the whole task once with the keyboard only.
