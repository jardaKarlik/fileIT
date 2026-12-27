// src/components/WobbleCard/index.tsx
// Plain-CSS port of Aceternity UI "Wobble Card"
// (https://ui.aceternity.com/components/wobble-card) —
// "a card effect that translates and scales on mousemove", with the official
// noise.webp texture, a cursor-following glow, and a springy overshoot easing.
// No framer-motion required; motion is driven by CSS vars set on mousemove.
import React, { useRef } from 'react';
import './WobbleCard.css';

export interface WobbleCardProps {
  children?: React.ReactNode;
  containerClassName?: string;
  className?: string;
  /** Max translate toward the cursor, in px. Default 8. */
  translate?: number;
  /** Max tilt toward the cursor, in degrees. Default 4. */
  tilt?: number;
}

export function WobbleCard({
  children,
  containerClassName,
  className,
  translate = 8,
  tilt = 4,
}: WobbleCardProps) {
  const ref = useRef<HTMLDivElement>(null);

  const onMove = (e: React.MouseEvent<HTMLDivElement>) => {
    const el = ref.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    // Normalised cursor position inside the card: -0.5 … +0.5
    const nx = (e.clientX - rect.left) / rect.width - 0.5;
    const ny = (e.clientY - rect.top) / rect.height - 0.5;
    el.style.setProperty('--wx', nx.toFixed(4));
    el.style.setProperty('--wy', ny.toFixed(4));
    el.style.setProperty('--tx', `${(nx * translate * 2).toFixed(2)}px`);
    el.style.setProperty('--ty', `${(ny * translate * 2).toFixed(2)}px`);
    el.style.setProperty('--rx', `${(-ny * tilt * 2).toFixed(2)}deg`);
    el.style.setProperty('--ry', `${(nx * tilt * 2).toFixed(2)}deg`);
  };

  const onLeave = () => {
    const el = ref.current;
    if (!el) return;
    el.style.setProperty('--wx', '0');
    el.style.setProperty('--wy', '0');
    el.style.setProperty('--tx', '0px');
    el.style.setProperty('--ty', '0px');
    el.style.setProperty('--rx', '0deg');
    el.style.setProperty('--ry', '0deg');
  };

  return (
    <div
      ref={ref}
      className={`wobble-container ${containerClassName ?? ''}`}
      onMouseMove={onMove}
      onMouseLeave={onLeave}
    >
      <div className={`wobble-card ${className ?? ''}`}>
        <div className="wobble-glow" aria-hidden="true" />
        <div className="wobble-noise" aria-hidden="true" />
        {children}
      </div>
    </div>
  );
}
