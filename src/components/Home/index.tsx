// src/components/Home/index.tsx — BETA design v3
// Cards row (dummy dashboard data) → title → three glass blocks
// (Organizér / Přehledy / File Manager) sharing one prompt-width row.
// The glass prompt box was removed at the user's request.
import { useEffect, useState } from 'react';
import { useStore } from '../../store';
import { api } from '../../utils/tauriApi';
import type { OcrAvailability } from '../../types';
import { GradientAnimation } from '../Background/GradientAnimation';
import { WobbleCard } from '../WobbleCard';
import './Home.css';

const ALERTS = [
  { src: 'GCP', color: '#FF5C5C', text: 'veřejný bucket' },
  { src: 'Azure', color: '#FFB020', text: '2 VM bez NSG' },
  { src: 'Cloudflare', color: '#FFB020', text: 'bez DNSSEC' },
  { src: 'AWS', color: '#FF5C5C', text: 'IAM klíč 180 dní' },
];

export function Home() {
  const { setScreen, lastRunTimestamp, lastRunFileCount, setDetectedClouds, setCompletedRun, setLastRun } = useStore();
  const ocrEnabled = useStore((s) => s.ocrEnabled);
  const setOcrEnabled = useStore((s) => s.setOcrEnabled);
  const [ocrAvail, setOcrAvail] = useState<OcrAvailability | null>(null);

  useEffect(() => {
    // On mount: init app state (check for pending confirmation, detect clouds)
    api.appInit().then((run) => {
      if (run) {
        setCompletedRun(run);
        if (run.confirmation_status === 'pending') {
          setScreen('confirmation');
          return;
        }
      }
      // Store last run info for display
      if (run) setLastRun(run.completed_at, run.files_moved);
    });

    api.detectClouds().then(setDetectedClouds);
    api.checkOcr().then(setOcrAvail).catch(() => setOcrAvail(null));
  }, []);

  function relativeTime(iso: string) {
    const diff = Date.now() - new Date(iso).getTime();
    const days = Math.floor(diff / 86_400_000);
    if (days === 0) return 'dnes';
    if (days === 1) return 'včera';
    if (days < 7) return `před ${days} dny`;
    if (days < 30) return `před ${Math.floor(days / 7)} týdny`;
    return `před ${Math.floor(days / 30)} měsíci`;
  }

  return (
    <div className="home-beta">
      <GradientAnimation
        containerClassName="home-beta-bg"
        gradientBackgroundStart="rgb(46, 0, 82)"
        gradientBackgroundEnd="rgb(8, 2, 28)"
        firstColor="255, 20, 147"    // --pink
        secondColor="107, 42, 162"   // --indigo-light
        thirdColor="254, 134, 91"    // --coral
        fourthColor="18, 113, 255"   // electric blue
        fifthColor="255, 79, 176"    // --pink-soft
        pointerColor="255, 20, 147"
        size="80%"
        blendingValue="hard-light"
      />

      <div className="home-beta-content">
        <span className="corner-tr">{`FILEIT · V${__APP_VERSION__} · HOME · BETA`}</span>
        <span className="corner-bl">N°00 · home β</span>

        {/* ── Dashboard cards (dummy data, wobble + 1/4 visual per card) ──── */}
        <div className="home-cards">
          <WobbleCard containerClassName="home-card-wrap" className="home-card accent-blue">
            <div className="home-card-visual" aria-hidden="true">
              <svg viewBox="0 0 48 48" width="50" height="50">
                <g transform="rotate(-8 24 24)">
                  <rect x="16" y="7" width="20" height="27" rx="3"
                    fill="rgba(255,255,255,.12)" stroke="rgba(255,255,255,.55)" strokeWidth="1.3" />
                </g>
                <rect x="10" y="11" width="21" height="28" rx="3"
                  fill="rgba(255,255,255,.24)" stroke="rgba(255,255,255,.92)" strokeWidth="1.5" />
                <line x1="14" y1="18" x2="27" y2="18" stroke="rgba(255,255,255,.85)" strokeWidth="1.8" strokeLinecap="round" />
                <line x1="14" y1="23" x2="27" y2="23" stroke="rgba(255,255,255,.65)" strokeWidth="1.8" strokeLinecap="round" />
                <line x1="14" y1="28" x2="22" y2="28" stroke="rgba(255,255,255,.65)" strokeWidth="1.8" strokeLinecap="round" />
                <circle cx="34" cy="34" r="7.5" fill="#1271FF" stroke="rgba(255,255,255,.9)" strokeWidth="1.4" />
                <path d="M31 34l2 2 4-4.5" stroke="#fff" strokeWidth="2" fill="none" strokeLinecap="round" strokeLinejoin="round" />
              </svg>
            </div>
            <div className="home-card-body">
              <div className="home-card-tag">Revize</div>
              <div className="home-card-row">
                <span className="home-card-num">12</span>
                <span className="home-card-label">dokumentů<br />k revizi</span>
              </div>
            </div>
          </WobbleCard>

          <WobbleCard containerClassName="home-card-wrap" className="home-card accent-pink">
            <div className="home-card-visual" aria-hidden="true">
              <svg viewBox="0 0 48 48" width="50" height="50">
                <rect x="8" y="8" width="32" height="32" rx="5"
                  fill="rgba(255,255,255,.18)" stroke="rgba(255,255,255,.85)" strokeWidth="1.4" />
                <rect x="13" y="14" width="7" height="7" rx="2" fill="#FF4FB0" />
                <path d="M14.5 17.5l1.7 1.7 3.3-3.6" stroke="#fff" strokeWidth="1.6" fill="none" strokeLinecap="round" strokeLinejoin="round" />
                <line x1="23" y1="17.5" x2="35" y2="17.5" stroke="rgba(255,255,255,.85)" strokeWidth="1.8" strokeLinecap="round" />
                <rect x="13" y="22" width="7" height="7" rx="2" fill="#FF4FB0" />
                <path d="M14.5 25.5l1.7 1.7 3.3-3.6" stroke="#fff" strokeWidth="1.6" fill="none" strokeLinecap="round" strokeLinejoin="round" />
                <line x1="23" y1="25.5" x2="33" y2="25.5" stroke="rgba(255,255,255,.85)" strokeWidth="1.8" strokeLinecap="round" />
                <rect x="13" y="30" width="7" height="7" rx="2" fill="none" stroke="rgba(255,255,255,.75)" strokeWidth="1.5" />
                <line x1="23" y1="33.5" x2="30" y2="33.5" stroke="rgba(255,255,255,.55)" strokeWidth="1.8" strokeLinecap="round" />
              </svg>
            </div>
            <div className="home-card-body">
              <div className="home-card-tag">Schvalování</div>
              <div className="home-card-row">
                <span className="home-card-num">8</span>
                <span className="home-card-label">schvalovacích<br />tasků čeká</span>
              </div>
            </div>
          </WobbleCard>

          <WobbleCard containerClassName="home-card-wrap" className="home-card accent-amber">
            <div className="home-card-visual" aria-hidden="true">
              <svg viewBox="0 0 48 48" width="50" height="50">
                <line x1="6" y1="40" x2="42" y2="40" stroke="rgba(255,255,255,.4)" strokeWidth="1.2" />
                <polyline points="6,32 14,30 20,34 26,12 32,28 38,26 42,27"
                  fill="none" stroke="rgba(255,255,255,.95)" strokeWidth="2.2"
                  strokeLinecap="round" strokeLinejoin="round" />
                <circle cx="26" cy="12" r="6.5" fill="none" stroke="rgba(255,92,92,.65)" strokeWidth="1.5" />
                <circle cx="26" cy="12" r="3.8" fill="#FF5C5C" />
              </svg>
            </div>
            <div className="home-card-body">
              <div className="home-card-tag">Alerty · 4</div>
              <ul className="home-alerts">
                {ALERTS.map((a) => (
                  <li className="home-alert" key={a.src}>
                    <span className="home-alert-dot" style={{ background: a.color }} />
                    <span className="home-alert-src">{a.src}</span>
                    <span className="home-alert-text">{a.text}</span>
                  </li>
                ))}
              </ul>
            </div>
          </WobbleCard>
        </div>

        {/* ── Head ─────────────────────────────────────────────────────────── */}
        <div className="home-beta-head">
          <div className="home-beta-eyebrow">
            <span className="home-beta-eyebrow-line" />
            <span>Vítejte zpět</span>
          </div>
          <h1 className="home-beta-title">
            Co budeme dělat <em>dnes?</em>
          </h1>
          {lastRunTimestamp && (
            <div className="lastrun-pill">
              <span className="lastrun-pill-dot" />
              Poslední spuštění {relativeTime(lastRunTimestamp)}
              {lastRunFileCount != null && <> · {lastRunFileCount} souborů</>}
            </div>
          )}
        </div>

        {/* ── Three blocks — same glass style, one row at cards' width ─────── */}
        <div className="home-blocks">
          <div className="home-block">
            <div className="home-block-top">
              <span className="home-block-tag blue">Režim 1 · 2</span>
            </div>
            <h3 className="home-block-title">Organizér dokumentů</h3>
            <p className="home-block-desc">
              Začněte analýzou disků, nebo rovnou uspořádejte složky — s náhledem před každým přesunem.
            </p>
            <div className="home-block-actions">
              <button type="button" className="home-block-btn primary" onClick={() => setScreen('file_types')}>
                Začít analýzu <span>→</span>
              </button>
              <button type="button" className="home-block-btn ghost" onClick={() => setScreen('restructure')}>
                Uspořádat složky
              </button>
            </div>
          </div>

          <div className="home-block">
            <div className="home-block-top">
              <span className="home-block-tag pink">Metadata</span>
            </div>
            <h3 className="home-block-title">Přehledy / Analyzy</h3>
            <p className="home-block-desc">
              Reporty z metadat dokumentů — klienti, instituce, typy. Vrstvený graf se vrací.
            </p>
            <div className="home-block-actions">
              <button type="button" className="home-block-btn primary" onClick={() => setScreen('dashboard')}>
                Otevřít přehledy <span>→</span>
              </button>
            </div>
          </div>

          <div className="home-block">
            <div className="home-block-top">
              <span className="home-block-tag amber">Nové</span>
            </div>
            <h3 className="home-block-title">File Manager</h3>
            <p className="home-block-desc">
              Nejprve plný sken disku do databáze metadat — z něj pak běží Joby z knihovny:
            </p>
            <div className="home-block-chips">
              <span className="home-job-chip">Měsíční report starých souborů</span>
              <span className="home-job-chip">Duplicitní fotky a dokumenty</span>
            </div>
            <div className="home-block-actions">
              <button type="button" className="home-block-btn primary" onClick={() => undefined}>
                Spustit plný sken <span>→</span>
              </button>
            </div>
          </div>
        </div>

        {/* ── Bottom pill row ──────────────────────────────────────────────── */}
        <div className="home-beta-bottom">
          <div className={`home-ocr-pill ${ocrEnabled ? 'on' : ''}`}>
            <button
              type="button"
              role="switch"
              aria-checked={ocrEnabled}
              className={`home-ocr-switch ${ocrEnabled ? 'on' : ''}`}
              onClick={() => setOcrEnabled(!ocrEnabled)}
            >
              <span className="home-ocr-thumb" />
            </button>
            <span className="home-ocr-pill-text">
              OCR skenů {ocrEnabled ? 'zapnuto' : 'vypnuto'}
            </span>
          </div>
          {ocrAvail && !ocrAvail.installed && (
            <span className="ocr-missing-note">Indra OCR není nainstalováno</span>
          )}
          <div className="home-how-pill" onClick={() => setScreen('how_it_works')} role="button" tabIndex={0}>
            <span className="home-how-pill-icon">?</span>
            <span>Jak to funguje</span>
            <span className="home-how-pill-arrow">→</span>
          </div>
        </div>
      </div>
    </div>
  );
}
