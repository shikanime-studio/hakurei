Slice 2 landed: #62 (squash-merged), closing this issue.

Verified against the acceptance criteria:

- [x] Authenticated peer observes battle events via cursor-poll (GET
      /events?since=<tick> -> {events:[{tick,event}...],latest:N}).
- [x] Event payload shape is a serde projection of the sim's own Event enum
      (Serialize/Deserialize added to Event + Coord) — generated from the
      authoritative types, not hand-mirrored. Documented mapping: JSON is the
      enum itself, tagged by variant name.
- [x] Unauthenticated callers get 401; Agent Card remains the only open route.
- [x] Live e2e: drove a battle via the gRPC agent and polled — since=3 returned
      exactly the tick-4 events; since=999 returned empty; default returned full
      history with latest=4. (The first live run caught a real bug: a String
      extractor read the request body instead of the query string, so the cursor
      was ignored — fixed with RawQuery.)

# 45 acceptance criteria are now all satisfied across #61 (slice 1) and #62

(slice 2); closing the parent.
