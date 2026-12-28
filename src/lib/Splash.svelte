<script lang="ts">
  // The startup screen: a laser dot traces the Photon Finish logo, the logo
  // fills in, and the screen fades away to show the program.
  // The shapes are the paths from Logo_Icon/PhotonFinish_Icon_Logo2.svg.
  import { onMount } from "svelte";

  let { ondone }: { ondone: () => void } = $props();

  let leaving = $state(false);
  let finished = false;

  function finish() {
    if (finished) return;
    finished = true;
    ondone();
  }

  // A click or a key press skips the rest of the animation. The key press is used
  // up here so it cannot also do something in the program underneath.
  function skip(event: Event) {
    event.preventDefault();
    event.stopPropagation();
    leaving = true;
  }

  function faded(event: AnimationEvent) {
    if (event.target === event.currentTarget) finish();
  }

  onMount(() => {
    // In case the fade never reports back, never leave the program covered.
    const timer = setTimeout(finish, 5000);
    return () => clearTimeout(timer);
  });
</script>

<svelte:window onkeydowncapture={skip} />

<div class={["splash", { leaving }]} role="presentation" onclick={skip} onanimationend={faded}>
  <svg role="img" aria-label="Photon Finish" viewBox="-8 -8 334 116">
    <defs>
      <linearGradient id="splash-bowl" x1="52.84" y1="67.76" x2="90.12" y2="8.68" gradientUnits="userSpaceOnUse">
        <stop offset="0" stop-color="#5b6cff" />
        <stop offset="1" stop-color="#22d3ff" />
      </linearGradient>
    </defs>
    <path class="f-fill" d="M.34,99.33L19.51,9.16c1-4.73,5.64-8.55,10.36-8.55h35.76l-3.63,17.1h-27.21l-5.95,27.98h27.21l-3.64,17.11h-27.2l-7.77,36.53H.34Z" />
    <path class="bowl-fill" fill="url(#splash-bowl)" d="M71.85.61c17.17,0,28.14,13.92,24.49,31.09-3.65,17.17-20.53,31.1-37.71,31.1l3.64-17.11c7.73,0,15.32-6.26,16.97-13.99,1.64-7.73-3.3-13.99-11.02-13.99L71.85.61Z" />
    <g class="burn">
      <path class="trace f-trace" pathLength="1" d="M.34,99.33L19.51,9.16c1-4.73,5.64-8.55,10.36-8.55h35.76l-3.63,17.1h-27.21l-5.95,27.98h27.21l-3.64,17.11h-27.2l-7.77,36.53H.34Z" />
      <path class="trace bowl-trace" pathLength="1" d="M71.85.61c17.17,0,28.14,13.92,24.49,31.09-3.65,17.17-20.53,31.1-37.71,31.1l3.64-17.11c7.73,0,15.32-6.26,16.97-13.99,1.64-7.73-3.3-13.99-11.02-13.99L71.85.61Z" />
    </g>
    <g class="beam">
      <path class="dot f-dot" pathLength="1" d="M.34,99.33L19.51,9.16c1-4.73,5.64-8.55,10.36-8.55h35.76l-3.63,17.1h-27.21l-5.95,27.98h27.21l-3.64,17.11h-27.2l-7.77,36.53H.34Z" />
      <path class="dot bowl-dot" pathLength="1" d="M71.85.61c17.17,0,28.14,13.92,24.49,31.09-3.65,17.17-20.53,31.1-37.71,31.1l3.64-17.11c7.73,0,15.32-6.26,16.97-13.99,1.64-7.73-3.3-13.99-11.02-13.99L71.85.61Z" />
    </g>
    <g class="word photon">
      <path d="M145.69,1.31Q142.41,0,136.75,0q-3.59,0-6.14.03t-4.76.16-4.68.42l-5.89,41.97h9.23l2.22-15.71c.89.12,1.81.23,2.77.32q2.62.25,5.37.25,5.16,0,8.33-1.1,3.16-1.09,4.9-3.98,1.72-2.89,2.46-8.24.79-5.37-.39-8.43Q148.97,2.61,145.69,1.31ZM141.37,13.39q-.36,2.92-1.15,4.43-.8,1.52-2.2,2.06-1.39.56-3.82.56h-6.57l1.89-13.4c2.07-.03,4.39-.04,6.98-.04q2.19,0,3.37.54,1.2.54,1.53,1.94Q141.74,10.88,141.37,13.39Z"/>
      <path d="M176.78,11.74q-3.35,0-7.02,1.97-2.84,1.52-5.91,4.34c.17-.57.35-1.18.54-1.87q.76-2.73,1.14-5.59l1.46-10.59h-9l-5.97,42.58h9l2.55-18.6c1.91-1.49,3.56-2.63,4.93-3.4q2.25-1.24,4.44-1.24,1.47,0,1.95.7t.25,2.64l-2.86,19.9h9l3.17-22.32q.6-4.14-1.43-6.33Q180.98,11.74,176.78,11.74Z"/>
      <path d="M217.63,37.02q1.92-3.38,2.7-9.03.86-5.98-.32-9.5t-4.54-5.13-8.88-1.62-9.1,1.52-5.44,4.9-2.74,9.09.46,9.38,4.61,5.1,8.87,1.58,9-1.46T217.63,37.02ZM211.1,27.25q-.56,3.78-1.4,5.85-.86,2.07-2.32,2.88-1.46.82-3.9.82-2.36,0-3.58-.73-1.23-.73-1.43-2.67-.22-1.95.27-5.41.54-3.95,1.43-6.04.88-2.07,2.38-2.84,1.49-.8,3.91-.8,2.32,0,3.5.77,1.2.76,1.4,2.67Q211.58,23.66,211.1,27.25Z"/>
      <path d="M317.07,15.52q-.86-1.9-2.68-2.83t-4.32-.95q-3.72,0-7.57,2.13c-2.13,1.17-4.18,2.75-6.17,4.69v-6.03h-7.06l-4.2,30.05h9l2.62-18.66c1.84-1.45,3.44-2.57,4.77-3.3q2.22-1.22,4.23-1.28,1.71-.06,2.22.76.51.83.22,2.89l-2.8,19.59h9.06l3.16-22.32Q317.92,17.4,317.07,15.52Z"/>
      <path d="M276.19,13.36q-3.36-1.62-8.89-1.62t-9.1,1.52-5.44,4.9-2.73,9.09.45,9.38,4.63,5.1,8.85,1.58,9-1.46,5.38-4.83,2.72-9.03q.84-5.98-.34-9.5Q279.54,14.96,276.19,13.36ZM271.81,27.25q-.55,3.78-1.4,5.85-.86,2.07-2.32,2.88-1.46.82-3.88.82-2.38,0-3.6-.73-1.21-.73-1.43-2.67-.21-1.95.27-5.41.56-3.95,1.43-6.04.89-2.07,2.38-2.84,1.49-.8,3.92-.8,2.31,0,3.49.77,1.2.76,1.4,2.67Q272.29,23.66,271.81,27.25Z"/>
      <path d="M228.12,34.86q-.61,3.88,1.56,6.17t6.35,2.28q.98,0,2.49-.12,1.53-.12,3.14-.39,1.62-.28,2.77-.64l-.42-6.15h-4.09q-1.76,0-2.3-.61-.56-.61-.31-2.25l2.1-14.71h8.36l.86-5.91h-8.38l1.19-8.33h-8.87l-1.21,8.35-5.49.29-.72,5.6h5.35L228.12,34.86Z"/>
    </g>
    <g class="word finish">
      <path d="M121,57.29q-3.72,0-6.03,1.91t-2.86,5.51l-4.81,34.62h5.37l2.72-19.41,17.53-.05.61-4.08h-17.56l1.38-9.79q.31-2.38,1.4-3.27,1.08-.87,3.4-.87h15.64l.73-4.15q-4.02-.29-8.52-.36Q125.49,57.29,121,57.29Z"/>
      <polygon points="139.8 99.33 144.91 99.33 149.05 69.7 143.93 69.7 139.8 99.33"/>
      <path d="M149.34,57.11h-2.42q-1.46,0-1.65,1.52l-.48,3.4q-.19,1.71,1.52,1.71h2.36q1.47,0,1.71-1.46l.42-3.46q.13-.74-.24-1.22T149.34,57.11Z"/>
      <path d="M180.83,69.88q-1.67-.91-4.17-.91-3.41,0-6.97,1.93-3.36,1.81-7.31,5.29l.41-6.49h-4.13l-4.2,29.63h5.18l2.66-19.31c2.61-2.02,4.89-3.64,6.82-4.82q3.05-1.85,5.95-1.85,2.13,0,2.86,1.11t.38,4.01l-2.99,20.86h5.18l3.16-22.14q.37-2.73-.39-4.57Q182.51,70.8,180.83,69.88Z"/>
      <path d="M257.58,68.97q-3.42,0-6.98,1.93-3.26,1.75-7.07,5.1c.19-.7.38-1.5.57-2.43q.52-2.47.83-4.9l1.63-11.92h-5.16l-6.03,42.58h5.17l2.68-19.25c2.61-2.06,4.89-3.7,6.81-4.88q3.04-1.85,5.97-1.85,2.13,0,2.86,1.11t.36,4.01l-2.99,20.86h5.18l3.17-22.14q.54-4.09-1.38-6.15Q261.28,68.97,257.58,68.97Z"/>
      <path d="M222.83,69.12q-2.25-.15-4.32-.15-3.76-.06-6.4.5t-4.15,2.06-1.85,4.43q-.25,2.2.31,3.75.54,1.56,1.91,2.64,1.37,1.11,3.44,2.07l8.27,3.66q1.33.6,2.25,1.07.92.45,1.34,1.12.42.67.25,1.94-.25,1.4-1.2,2.13-.93.73-3,1.01-2.07.27-5.85.33-1.46,0-3.11-.03-1.63-.03-3.28-.1-1.63-.06-3.09-.17l-.62,3.76q2.19.25,3.65.44,1.46.17,3.14.3,1.66.12,4.53.12,4.13,0,7.05-.45,2.93-.47,4.67-2.01,1.72-1.55,2.14-4.85.31-2.3-.23-3.79-.54-1.49-1.94-2.55-1.4-1.07-3.72-2.05l-8.27-3.64q-1.9-.86-2.86-1.68-.98-.82-.73-2.64.19-1.46.96-2.1.8-.64,2.38-.79,1.59-.16,4.14-.16,3.28.06,6.08.12,2.79.07,5.59.19l.69-3.72q-1.71-.24-3.81-.41Q225.09,69.28,222.83,69.12Z"/>
      <path d="M199.48,57.11h-2.44q-1.46,0-1.65,1.52l-.48,3.4q-.18,1.71,1.53,1.71h2.37q1.45,0,1.7-1.46l.42-3.46q.12-.74-.23-1.22T199.48,57.11Z"/>
      <polygon points="189.92 99.33 195.04 99.33 199.17 69.7 194.06 69.7 189.92 99.33"/>
    </g>
  </svg>
</div>

<style>
  .splash {
    position: fixed;
    inset: 0;
    z-index: 1000;
    display: grid;
    place-items: center;
    background: #0f1b33;
    animation: fade-out 0.5s ease 2.9s forwards;
  }
  .splash.leaving {
    animation: fade-out 0.25s ease forwards;
  }
  svg {
    width: min(470px, 60vw);
    overflow: visible;
  }

  .f-fill {
    fill: #fff;
    animation: fade-in 0.45s ease-out 1s both;
  }
  .bowl-fill {
    animation: fade-in 0.45s ease-out 1.4s both;
  }
  .word {
    fill: #fff;
    animation: slide-in 0.4s ease-out both;
  }
  .photon {
    animation-delay: 1.55s;
  }
  .finish {
    animation-delay: 1.7s;
  }

  /* The orange line the laser leaves behind. */
  .burn {
    filter: drop-shadow(0 0 1.5px #f46c1f);
  }
  .trace {
    fill: none;
    stroke: #f47f2e;
    stroke-width: 1.4;
    stroke-linejoin: round;
    stroke-dasharray: 1;
  }
  .f-trace {
    animation:
      draw 0.9s ease-in-out 0.15s both,
      fade-away 0.4s ease-in 1.3s forwards;
  }
  .bowl-trace {
    animation:
      draw 0.5s ease-in-out 0.95s both,
      fade-away 0.4s ease-in 1.6s forwards;
  }

  /* The laser dot: a dash so short that its round ends make a circle. */
  .beam {
    filter: drop-shadow(0 0 2px #22d3ff) drop-shadow(0 0 5px #22d3ff);
  }
  .dot {
    fill: none;
    stroke: #fff;
    stroke-width: 5;
    stroke-linecap: round;
    stroke-dasharray: 0.001 1;
    opacity: 0;
  }
  .f-dot {
    animation:
      travel 0.9s ease-in-out 0.15s both,
      lit 1.05s linear;
  }
  .bowl-dot {
    animation:
      travel 0.5s ease-in-out 0.95s both,
      lit 0.5s linear 0.95s;
  }

  @keyframes draw {
    from {
      stroke-dashoffset: 1;
    }
    to {
      stroke-dashoffset: 0;
    }
  }
  @keyframes travel {
    from {
      stroke-dashoffset: 0;
    }
    to {
      stroke-dashoffset: -1;
    }
  }
  @keyframes lit {
    from,
    to {
      opacity: 1;
    }
  }
  @keyframes fade-in {
    from {
      opacity: 0;
    }
  }
  @keyframes fade-away {
    to {
      opacity: 0;
    }
  }
  @keyframes slide-in {
    from {
      opacity: 0;
      transform: translateX(-10px);
    }
  }
  @keyframes fade-out {
    to {
      opacity: 0;
    }
  }

  /* For people who have asked their computer for less motion: show the
     finished logo for a moment, then fade. */
  @media (prefers-reduced-motion: reduce) {
    .splash {
      animation-delay: 1.2s;
    }
    .splash.leaving {
      animation-delay: 0s;
    }
    .f-fill,
    .bowl-fill,
    .word {
      animation: none;
    }
    .burn,
    .beam {
      display: none;
    }
  }
</style>
