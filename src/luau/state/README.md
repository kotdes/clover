# State

Reactive state for Clover: `Value`, `Computed`, `Observer`, `ForValues`, `ForKeys`, `ForPairs`, `Spring`, `Tween`, `Contextual`, and the scope functions `scoped`, `innerScope`, `deriveScope` and `doCleanup`. Documented in `docs/state.md`.

## Provenance

The design and the API follow [Fusion](https://github.com/dphfox/Fusion) 0.3, which is MIT licensed (`LICENSE-Fusion`). Pantheon is written against Fusion 0.3, so matching its semantics keeps the Pantheon port mechanical. This is a new implementation in plain Luau with no Roblox APIs. These parts mirror Fusion's published design closely:

- the update graph: lazy and eager nodes, `valid`, `invalid` and `busy` validity, and re-evaluation only when a dependency meaningfully changed ("monotonic painting");
- the similarity rules that decide whether a change propagates;
- the reuse rules of the `For` family: `ForValues` roams by value, `ForKeys` by key, `ForPairs` matches pairs exactly;
- the closed-form spring solution.

## Differences from Fusion

- Change times are integer counters, not `os.clock`, so two changes can never tie.
- There is no global timer object. A spring or tween is in an active set only while it moves, and a settled one leaves it. `State.isAnimating()` tells whether anything is moving, which is how an idle app stops asking for frames.
- A settled spring or tween snaps to the goal object itself, not to a value converted through its animation space, so a colour lands on exactly the colour it was given.
- `Spring` and `Tween` animate numbers, `vector`, `Color3` (in Oklab, alpha included) and arrays of numbers.
- Observers run in the order they were created.
- A table that is returned by a `For` object must be an array to be used as children, because the order of other tables is not defined.
- There is no `New`, `Hydrate` or `OnEvent`. Elements are made with `Frame {}` and `Text {}`. Events come with input.
