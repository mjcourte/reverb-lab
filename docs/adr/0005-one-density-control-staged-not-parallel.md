# ADR-0005: Drive six structural settings from one density control, staged not parallel

**Status** Accepted · **Date** unknown, recorded 2026-12-12

## Context

The network has six structural controls — line count, scatter, per-line diffusion, input
diffusion, pan spread, modulation depth — plus per-line overrides. Exposed individually
that is roughly 400 values, which is not a musical instrument. They are also not
independent in any useful way: the settings that sound good form a one-dimensional curve.

## Decision

One `density` control, which is the arc length along that curve. The curves are **staged,
not parallel**, and the staging is the reason this is a module rather than six `lerp`
calls.

Scatter opens first, because it is the actual delay-to-reverb axis: it turns independent
taps into a network. Per-line diffusion follows, since smearing a still-isolated tap only
makes one blurry echo. Input diffusion comes last of the three because it costs transient
definition, which a listener notices first and forgives least. Modulation arrives only once
the tail is dense enough for pitch movement to read as shimmer rather than wobble.

## Alternatives

**Ramp everything together.** Gives a half-scattered, half-diffuse mush in the middle that
is neither a delay nor a reverb.

**Put decay, size, tone or character on the spine.** Rejected: those are the *deviations* a
user makes to own a sound. Tone especially — a bright cloud and a dark cloud are equally
dense, so putting damping here would darken the reverb for no stated reason.

## Consequences

`Lines (Max)` becomes a CPU ceiling rather than a sound control, since the spine makes its
whole journey within whatever ceiling is set. The clean end must stay genuinely clean:
density 0.0 to 0.2 never reaches the mixing threshold, which is what makes it a delay
rather than a thin reverb.

## Evidence

`reverb-measure -- --density-sweep` prints the staging and is what the header diagram is
drawn from — twice now, after R11 and R16 left that diagram showing line counts and a
modulation depth the code no longer produces.
