# Kyorin on a phone

These are discussion notes, not release plans.

## What should feel familiar?

Keep Java Edition’s world rules, crafting recipes, inventory grid and all nine hotbar slots in their usual order. Adapt the gestures to a thumb. When dragging redstone dust into a chest, for example, lifting the stack just above your finger and highlighting the target slot could help you see where it will land.

## Two open questions

**When should the hotbar switch items?** A preview on touch, with selection on release, could prevent accidental switches during a swipe. Instant selection could save time when you need a water bucket mid-fall.

**Which world belongs next to Play?** Put one prominent **Play** button next to the world’s name. Showing the last world is handy, unless you opened a test world yesterday and want to get back to your city today. Should you be able to pin a favorite instead? The launcher shouldn’t silently switch worlds or upgrade a save without asking.

## What should the player control?

Let players adjust render distance and the frame rate limit with the world still in view. Skip unnecessary work automatically, but ask before hiding the mountains someone chose as the backdrop for their home.

## Checks for [build 2c658569](https://github.com/d1d2dopamine/kyorin/commit/2c65856978c73da0256572e6a7e58203e8d5c52c)

- If Android cancels a touch without taking focus away, the next inventory tap can be lost.
- At 320 dp wide, the HUD editor can cut off **Save**.
- Reopening a text field after **Back** can put the cursor at the end instead of restoring the selection.
