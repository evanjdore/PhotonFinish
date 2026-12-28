<script lang="ts">
  // Shown while a preview is being worked out: the Photon Finish mark being burned in,
  // one line at a time, the way the engraver would do it.
</script>

<span class="working" role="status">
  <svg viewBox="-4 -4 108 108" aria-hidden="true">
    <path class="shape f" pathLength="1" d="M1.03,100L20.44,8.66C21.46,3.88,26.16,0,30.94,0h36.22l-3.68,17.32h-27.56l-6.02,28.35h27.56l-3.69,17.32h-27.56l-7.86,37.01H1.03Z" />
    <path class="shape bowl" pathLength="1" d="M73.46,0c17.4,0,28.5,14.1,24.8,31.5-3.69,17.39-20.79,31.49-38.19,31.49l3.69-17.32c7.82,0,15.52-6.35,17.18-14.17,1.66-7.83-3.33-14.18-11.16-14.18L73.46,0Z" />
  </svg>
  <span class="words">Working…</span>
</span>

<style>
  .working {
    position: relative;
    display: grid;
    place-items: center;
    width: min(34%, 5.5rem);
    aspect-ratio: 1;
  }
  svg {
    width: 100%;
    height: 100%;
    overflow: visible;
  }
  /* Scorch-brown, so it reads as a burn on any material. */
  .shape {
    fill: rgb(45 28 14);
    fill-opacity: 0;
    stroke: rgb(45 28 14 / 0.75);
    stroke-width: 2.5;
    stroke-linejoin: round;
    /* Square ends, so nothing shows before the line starts. */
    stroke-linecap: butt;
    stroke-dasharray: 1;
    stroke-dashoffset: 1;
    animation: burn 2.4s ease-in-out infinite;
  }
  /* The outline is traced, the shape fills in, and it fades to start again. */
  @keyframes burn {
    0% {
      stroke-dashoffset: 1;
      fill-opacity: 0;
      opacity: 1;
    }
    50% {
      stroke-dashoffset: 0;
      fill-opacity: 0;
      opacity: 1;
    }
    70% {
      stroke-dashoffset: 0;
      fill-opacity: 0.55;
      opacity: 1;
    }
    85% {
      stroke-dashoffset: 0;
      fill-opacity: 0.55;
      opacity: 1;
    }
    100% {
      stroke-dashoffset: 0;
      fill-opacity: 0.55;
      opacity: 0;
    }
  }
  /* For people who have asked their computer for less movement: a gentle fade. */
  @media (prefers-reduced-motion: reduce) {
    .shape {
      stroke-dashoffset: 0;
      fill-opacity: 0.45;
      animation: breathe 2.4s ease-in-out infinite;
    }
    @keyframes breathe {
      50% {
        opacity: 0.35;
      }
    }
  }
  /* Still said aloud by a screen reader, but not shown. */
  .words {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
