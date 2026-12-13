# Lumina landing demo

From this directory, with repository dependencies installed:

```sh
bun run dev -- --host 127.0.0.1 --port 5183
bun run build
```

Open the URL printed by Vite. Edit the brief, choose a work type, then select **Build a starting plan**. Check steps and use **Copy plan** to take the result with you.

**Planning notebook** opens the olive workspace for observations and open questions. **Use notes in plan** returns to the production desk and carries those notes into the result. Switching modes preserves fields. Reloading clears changes, as stated on the page.

This is an interactive concept: plans use local templates, not live LLM responses. No forms send data to a service. The visual directions were authored by the design agent, validated and machine-reviewed in the fork's local Compose catalog, then selected by the user. Selection provenance lives in `.impeccable/surfaces/index-html.md`; local catalog and review artifacts remain uncommitted. No `/roll` endpoint is used.

With the dev server running on port 5183, run `bun run test`. Set `LUMINA_TEST_URL` to test a different origin. The check exercises both modes, plan and clipboard behavior, input validation, keyboard entry, and desktop/mobile layouts. It also blocks nonlocal browser requests and any `/roll` request.
