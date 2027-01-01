# Get started with Hakurei

You run the game on your own computer, and win your first duel.

## Before you begin

- [Set up your computer](../develop.md#set-up-your-computer) and get the code. There
  is no download yet.

## Start the game

1. In the folder of the code, start the server:

   ```sh
   cargo run -p hakurei-server -- --addr 127.0.0.1:50051
   ```

2. In a second terminal, start the game:

   ```sh
   cargo run -p hakurei-app
   ```

   The first time takes some minutes, while it is built.

3. Press **Begin**, and choose Reimu or Marisa. You play both in a duel. The other
   one comes along.

You stand at the Hakurei Shrine.

## Walk

1. Click the ground to walk there, or a person to walk up to them.
2. To go far, open the map with `M`, and click where you want to be.
3. Press `F` to talk to who is beside you.

The goal of the story is at the top right, and it's red on the map.

## Win a duel

1. Walk up to somebody on a red cell, and press `F`.
2. Choose your cards. Click a card, or press its number. Then press `Space`.
3. On your turn, click a blue cell to walk there. Each step costs one movement
   point (MP).
4. Click a card, then a red cell, to cast it. It costs action points (AP). Orange
   cells are the ones that it hits.
5. Leave pink cells. A card was declared there, and it goes off at the next turn of
   who declared it. If you hurt them enough before that, the card breaks.
6. Press `Space` to end your turn. Your points come back at your next one.

You win when all opponents are down to 0 HP. Point at anybody to see their health
and their cards.

## What's next

- [What you can do](README.md#what-you-can-do)
- [Keys and commands](reference.md)
