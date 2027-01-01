import {
  memo,
  useEffect,
  useRef,
  type CSSProperties,
  type SVGProps,
} from "react";

// One eye of the peacock's tail, drawn from the outer vane to the pupil.
const VANE =
  "M0-50C30-50 42-25 42-2 42 24 20 52 0 52-20 52-42 24-42-2-42-25-30-50 0-50Z";

export function Mark(props: SVGProps<SVGSVGElement>) {
  return (
    <svg viewBox="0 0 24 24" className="mark" aria-hidden="true" {...props}>
      <path
        className="vane"
        d="M12 .8C17.9.8 21.4 5.4 21.4 10.6 21.4 16.6 16.2 23.2 12 23.2 7.8 23.2 2.6 16.6 2.6 10.6 2.6 5.4 6.1.8 12 .8Z"
      />
      <path
        className="iris"
        d="M12 5.2c4.1 0 6.5 2.8 6.5 6.2 0 4-3.3 8-6.5 8s-6.5-4-6.5-8c0-3.4 2.4-6.2 6.5-6.2Z"
      />
      <circle className="pupil" cx="12" cy="12.6" r="3.5" />
      <circle className="glint" cx="13.3" cy="11.3" r="1" />
    </svg>
  );
}

export function Brand() {
  return (
    <span className="brand">
      <Mark />
      <span>Argus</span>
    </span>
  );
}

/** An eye at rest, for places with nothing to show yet. */
export function Rest() {
  return (
    <svg
      viewBox="0 0 48 48"
      className="rest"
      fill="none"
      stroke="currentColor"
      strokeWidth="2"
      aria-hidden="true"
    >
      <path d="M24 3.5C34 3.5 40.5 12 40.5 21.5 40.5 32.5 31 44.5 24 44.5S7.5 32.5 7.5 21.5C7.5 12 14 3.5 24 3.5Z" />
      <path d="M24 13c6.6 0 10.5 4.6 10.5 10.2 0 6.4-5.3 12.8-10.5 12.8s-10.5-6.4-10.5-12.8C13.5 17.6 17.4 13 24 13Z" />
      <circle cx="24" cy="24.5" r="4" fill="currentColor" stroke="none" />
    </svg>
  );
}

// Ninety-nine eyes here and one in the name make the hundred of the story.
const SPREAD = 100;
const ROWS = [
  [150, 9],
  [225, 12],
  [310, 15],
  [405, 18],
  [510, 21],
  [625, 24],
] as const;
const EYES = ROWS.flatMap(([radius, count]) => {
  const step = (SPREAD * 2) / (count - 1);
  const scale = (radius * step * Math.PI) / 180 / 150;
  return Array.from({ length: count }, (_, i) => {
    const turn = -SPREAD + i * step;
    const rad = (turn * Math.PI) / 180;
    const sin = Math.sin(rad),
      cos = Math.cos(rad);
    return {
      radius,
      scale,
      turn,
      x: sin * radius,
      y: -cos * radius,
      // The light comes from the upper right for every eye.
      glint: [(cos - sin) * 4.2, 7 - (sin + cos) * 4.2] as const,
    };
  });
});
const SHAFTS = EYES.map(
  ({ x, y }) => `M0 0L${x.toFixed(1)} ${y.toFixed(1)}`,
).join("");

// The barbs of one feather leave the shaft under the eye and sweep up past it.
const BARBS = [-1, 1]
  .flatMap((side) =>
    Array.from({ length: 32 }, (_, i) => {
      const down = i / 31;
      const root = 34 + down * 92;
      const reach =
        side * (26 + 58 * Math.sin(Math.PI * Math.min(1, 0.16 + down * 0.72)));
      const bend = [reach * 1.06, root - 40 + down * 18];
      const tip = [reach * Math.min(1, 0.25 + down * 7.5), down * 168 - 84];
      const at = (point: number[]) => point.map((n) => n.toFixed(1)).join(" ");
      return `M0 ${root.toFixed(1)}Q${at(bend)} ${at(tip)}`;
    }),
  )
  .join("");

const place = ({ radius, scale, turn }: (typeof EYES)[number]) =>
  `rotate(${turn.toFixed(2)}) translate(0 ${-radius}) scale(${scale.toFixed(3)})`;

/** The feathers never change, so the moving pupils do not repaint them. */
const Feathers = memo(() => (
  <svg className="tail feathers" viewBox="-720 -700 1440 1000" aria-hidden>
    <defs>
      <path id="barbs" d={BARBS} />
    </defs>
    <path d={SHAFTS} />
    {EYES.map((eye, i) => (
      <use key={i} href="#barbs" transform={place(eye)} />
    ))}
  </svg>
));

/** The open tail behind the launcher. Its pupils follow the pointer. */
export function Tail() {
  const canvas = useRef<SVGSVGElement>(null);
  const pupils = useRef<(SVGGElement | null)[]>([]);
  useEffect(() => {
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    let frame = 0;
    let at: { x: number; y: number } | undefined;
    const look = () => {
      frame = 0;
      const box = canvas.current?.getBoundingClientRect();
      if (!box || !box.width) return;
      const view = canvas.current!.viewBox.baseVal;
      const unit = view.width / box.width;
      EYES.forEach((eye, i) => {
        let shift = "";
        if (at) {
          const dx = (at.x - box.left) * unit + view.x - eye.x;
          const dy = (at.y - box.top) * unit + view.y - eye.y;
          const far = Math.hypot(dx, dy) || 1;
          const reach = (Math.min(1, far / 160) * 8) / far;
          const rad = (-eye.turn * Math.PI) / 180;
          const x = (dx * Math.cos(rad) - dy * Math.sin(rad)) * reach;
          const y = (dx * Math.sin(rad) + dy * Math.cos(rad)) * reach;
          shift = `translate(${x.toFixed(2)} ${y.toFixed(2)})`;
        }
        pupils.current[i]?.setAttribute("transform", shift);
      });
    };
    const ask = () => {
      frame ||= requestAnimationFrame(look);
    };
    const move = (e: PointerEvent) => {
      if (e.pointerType === "touch") return;
      at = { x: e.clientX, y: e.clientY };
      ask();
    };
    const rest = () => {
      at = undefined;
      ask();
    };
    window.addEventListener("pointermove", move, { passive: true });
    document.documentElement.addEventListener("pointerleave", rest);
    return () => {
      cancelAnimationFrame(frame);
      window.removeEventListener("pointermove", move);
      document.documentElement.removeEventListener("pointerleave", rest);
    };
  }, []);
  return (
    <>
      <Feathers />
      <svg
        ref={canvas}
        className="tail"
        viewBox="-720 -700 1440 1000"
        aria-hidden="true"
      >
        <defs>
          <g id="rings">
            <path className="rim" d={VANE} />
            <path
              className="vane"
              d={VANE}
              transform="translate(0 1.5) scale(.88)"
            />
            <path
              className="iris"
              d={VANE}
              transform="translate(0 5) scale(.6)"
            />
          </g>
        </defs>
        {EYES.map((eye, i) => (
          <g
            key={i}
            className="plume"
            style={{ "--fold": -eye.turn + "deg" } as CSSProperties}
          >
            <g transform={place(eye)}>
              <use href="#rings" />
              <g
                ref={(node) => {
                  pupils.current[i] = node;
                }}
              >
                <circle className="pupil" cy="7" r="12.5" />
                <circle
                  className="glint"
                  cx={eye.glint[0].toFixed(2)}
                  cy={eye.glint[1].toFixed(2)}
                  r="3.2"
                />
              </g>
            </g>
          </g>
        ))}
      </svg>
    </>
  );
}
