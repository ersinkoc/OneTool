'use client';

import { useEffect, useRef, useState } from 'react';

export function Sculpture() {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [paused, setPaused] = useState(false);
  const [ready, setReady] = useState(false);
  const playback = useRef<(pause: boolean) => void>(() => {});

  useEffect(() => {
    const el = canvas.current!;
    const motion = matchMedia('(prefers-reduced-motion: reduce)');
    let disposed = false;
    let stop: (() => void) | undefined;
    let freeze = motion.matches;
    setPaused(freeze);
    function change() {
      setPaused(motion.matches);
      playback.current(motion.matches);
    }
    motion.addEventListener('change', change);
    playback.current = value => { freeze = value; };
    import('./signal').then(({ mount }) => {
      if (disposed) return;
      const scene = mount(el, freeze);
      playback.current = scene.pause;
      stop = scene.dispose;
      setReady(true);
    }).catch(() => { /* Keep the pre-rendered illustration without WebGL. */ });
    return () => {
      disposed = true;
      motion.removeEventListener('change', change);
      stop?.();
    };
  }, []);

  return <div className={`art ${ready ? 'loaded' : ''}`}>
    <canvas ref={canvas} aria-hidden="true"/>
    <div className="register" aria-hidden="true"><i/><i/><i/><i/></div>
    <div className="artline mono"><span>Fig. 01</span> <b/> Tool loop</div>
    {ready && <button className="pause" aria-label={paused ? 'Play animation' : 'Pause animation'} onClick={() => {
      playback.current(!paused); setPaused(!paused);
    }}><svg viewBox="0 0 16 16" width="15" height="15" fill="currentColor" aria-hidden="true"><path d={paused ? 'M4 2L14 8 4 14Z' : 'M4 3H7V13H4ZM9 3H12V13H9Z'}/></svg></button>}
  </div>;
}
