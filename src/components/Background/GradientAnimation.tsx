// src/components/Background/GradientAnimation.tsx
// Faithful plain-CSS port of Aceternity UI "Background Gradient Animation"
// (https://ui.aceternity.com/components/background-gradient-animation).
//
// Structure mirrors the original component:
//   • 40deg backdrop linear-gradient (start → end)
//   • hidden SVG goo filter (feGaussianBlur → feColorMatrix → feBlend)
//   • blob layer blurred with `url(#goo) blur(40px)`
//   • five radial-gradient blobs on the original keyframes
//     (moveVertical 30s / moveInCircle 20s reverse / moveInCircle 40s linear /
//      moveHorizontal 40s / moveInCircle 20s) with offset transform-origins
//   • a sixth pointer blob that tracks the cursor
// Tailwind utilities are replaced by the accompanying plain CSS file.
import React, { useEffect, useId, useRef } from 'react';
import './GradientAnimation.css';

export interface GradientAnimationProps {
  gradientBackgroundStart?: string;
  gradientBackgroundEnd?: string;
  firstColor?: string;
  secondColor?: string;
  thirdColor?: string;
  fourthColor?: string;
  fifthColor?: string;
  pointerColor?: string;
  size?: string;
  blendingValue?: string;
  interactive?: boolean;
  className?: string;
  containerClassName?: string;
  children?: React.ReactNode;
}

export function GradientAnimation({
  gradientBackgroundStart = 'rgb(108, 0, 162)',
  gradientBackgroundEnd = 'rgb(0, 17, 82)',
  firstColor = '18, 113, 255',
  secondColor = '221, 74, 255',
  thirdColor = '100, 220, 255',
  fourthColor = '200, 50, 50',
  fifthColor = '180, 180, 50',
  pointerColor = '140, 100, 255',
  size = '80%',
  blendingValue = 'hard-light',
  interactive = true,
  className,
  containerClassName,
  children,
}: GradientAnimationProps) {
  const rootRef = useRef<HTMLDivElement>(null);
  // Per-instance filter id: SVG ids are document-global, so a literal id
  // would collide when two instances are mounted.
  const gooId = `bga-goo-${useId().replace(/[^a-zA-Z0-9_-]/g, '')}`;

  useEffect(() => {
    if (!interactive) return;
    const el = rootRef.current;
    if (!el) return;
    const onMove = (e: MouseEvent) => {
      const rect = el.getBoundingClientRect();
      el.style.setProperty('--mouse-x', `${e.clientX - rect.left}px`);
      el.style.setProperty('--mouse-y', `${e.clientY - rect.top}px`);
    };
    el.addEventListener('mousemove', onMove);
    return () => el.removeEventListener('mousemove', onMove);
  }, [interactive]);

  return (
    <div
      ref={rootRef}
      className={`bga ${containerClassName ?? ''}`}
      style={
        {
          '--gradient-background-start': gradientBackgroundStart,
          '--gradient-background-end': gradientBackgroundEnd,
          '--first-color': firstColor,
          '--second-color': secondColor,
          '--third-color': thirdColor,
          '--fourth-color': fourthColor,
          '--fifth-color': fifthColor,
          '--pointer-color': pointerColor,
          '--blending-value': blendingValue,
          '--bga-size': size,
          '--mouse-x': '0px',
          '--mouse-y': '0px',
        } as React.CSSProperties
      }
    >
      <svg className="bga-filter" aria-hidden="true" focusable="false">
        <defs>
          <filter id={gooId}>
            <feGaussianBlur in="SourceGraphic" stdDeviation="10" result="blur" />
            <feColorMatrix
              in="blur"
              mode="matrix"
              values="1 0 0 0 0  0 1 0 0 0  0 0 1 0 0  0 0 0 18 -8"
              result="goo"
            />
            <feBlend in="SourceGraphic" in2="goo" />
          </filter>
        </defs>
      </svg>

      <div className="bga-blobs" style={{ filter: `url(#${gooId}) blur(40px)` }}>
        <div className="bga-blob first" />
        <div className="bga-blob second" />
        <div className="bga-blob third" />
        <div className="bga-blob fourth" />
        <div className="bga-blob fifth" />
        {interactive && <div className="bga-pointer" />}
      </div>

      {children != null && (
        <div className={`bga-content ${className ?? ''}`}>{children}</div>
      )}
    </div>
  );
}
