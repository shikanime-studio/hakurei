Slice 1 landed: #61 (squash-merged as a574a5d), closing #59.

Verified against the acceptance criteria:

- [x] Agent Card serves at GET /.well-known/agent.json, unauthenticated.
- [x] Authenticated peer drives an entity through the full Apply path — live
      e2e: bound entity 2 as peer "tester", move accepted by the sim once its
      turn arrived ("accepted":true).
- [x] Peer tokens env-configured (HAKUREI_A2A_PEER_TOKENS), constant-time
      compared; tokenless SendMessage -> HTTP 401.
- [x] Ownership gate uniform: driving another subject's entity denied (-32002);
      BindEntity refuses entities owned by other subjects.
- [x] 9 unit tests green without a server; workspace suite 96 passed / 0 failed.

Remaining for #45: slice 2 (#60) — event fan-out to peers via cursor-poll.
