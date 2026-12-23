# Quickstart: composer input history

## A. Automated

```bash
pnpm --filter @micold/client test            # Jest, both packages
pnpm --filter @micold/client typecheck && pnpm --filter @micold/client lint
pnpm --filter @micold/client web:export:mock
pnpm --filter @micold/client e2e composer-history composer composer-enter shortcuts
```

Expected: all pass, in Chromium, Firefox and WebKit (`--project=<name>` for one). In CI the `run-e2e`
label adds the last two.

## B. Visual pass (light and dark)

Serve the mock export (`node e2e/serve.mjs dist-mock 8091` in `apps/client`) and open an agent session.

1. Send `a`, then `b`. Up, Up, Down shows `b`, `a`, `b`; the caret is at the end of the text each time.
2. Type a paragraph that wraps over three lines. Up moves the caret line by line; from the first line it
   shows the newest message; Down brings the paragraph back.
3. Send `/compact` with the list closed (Escape, then Enter). Up shows it and no list opens; typing opens
   the list.
4. Press **?** outside the field: the sheet names Up and Down for older and newer messages.

### Result, 2026-12-23

Run at f57d4fd5f on a fresh mock export, Chromium, 1280 x 800, light and dark, the same in both:

1. As expected, the caret at the end each time.
2. As expected, on a draft that wrapped over four lines: three presses moved the caret, the fourth showed `b`, and Down brought back
   the same text. The field shows two lines, and a text longer than that is shown from its top while the caret is at its end; the
   next key typed scrolls to it. No requirement covers this.
3. As expected.
4. As expected.

§C was not run: no real session here.

## C. With a real session

On the local stack, send `/compact` to an agent session, wait for it to finish, reload the page and press
Up: the field shows `/compact`, not the summary or a line starting with `<`.
