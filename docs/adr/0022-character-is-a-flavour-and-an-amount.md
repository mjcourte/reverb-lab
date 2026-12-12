# ADR-0022: Character is a flavour and an amount, not one axis

**Status** Accepted · **Date** unknown, recorded 2026-12-12 · See ADR-0007

## Context

The project opened by asking whether analog, tape and digital delay could be points on one
continuous axis, the way density is one axis over six structural settings (ADR-0005).

## Decision

They cannot. It is one discrete choice of flavour plus one continuous amount, clean at zero
for all three.

## Why the obvious parallel fails

Density works as an axis because its ends differ in **degree** — more lines, more scatter,
more diffusion. These differ in **kind**. A bucket brigade has no quantiser. A digital rack
has no clock-coupled filter. Tape has neither and has wow that neither has.

A line through all three would spend its middle on eight-bit bucket brigades, which is not
a device anyone has heard.

## Consequences

The amount axis is fitted per flavour, and the flavour decides which blocks the axis drives
at all. A test asserts each flavour touches only the blocks its medium has, so if they ever
blur the discrete dimension will say so.

This is the clearest case in the project of a macro being the wrong shape for a problem,
and it is kept because the question recurs: the answer for density is not the answer for
everything that has three settings.

## One claim of mine was wrong

In-loop saturation does **not** make distortion grow as the echo dies. A compressive shaper
distorts in proportion to level, so a decaying echo gets more linear each pass — measured
falling from 0.435 to 0.340. What the placement buys is the bounded loop, not more
distortion. ADR-0007's quantisation argument stands; this part of the saturation argument
did not.

Two more the measurement caught. Rounding in the quantiser is a limit cycle: one step fed
back at any gain above 0.5 rounds straight back to one step, so a 4-bit tail sat at 0.1125
for ever. It truncates now and accepts a deadband. And an in-loop saturator bounds its own
loop, which is what earns feedback past unity — at 1.5 over forty repeats a linear loop
would reach 1e7 and this settles at 1.338.
