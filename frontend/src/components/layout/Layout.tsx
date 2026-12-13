import { useEffect, useRef } from 'react';
import { NavLink, Link, Outlet, useLocation } from 'react-router';
import { useCatalog } from '../../api/queries';
import { useTheme } from '../../theme/useTheme';
import { Logo } from './Logo';
import styles from './Layout.module.css';

const NAV = [
  { to: '/studio/card', label: 'Player card' },
  { to: '/studio/compare', label: 'Compare' },
  { to: '/studio/scatter', label: 'Scatter' },
  { to: '/studio/leaderboard', label: 'Leaderboard' },
  { to: '/methodology', label: 'Methodology' },
];

function ThemeToggle() {
  const { mode, setMode } = useTheme();
  const dark = mode === 'dark';
  return (
    <button
      type="button"
      className={styles.themeToggle}
      aria-pressed={dark}
      onClick={() => setMode(dark ? 'light' : 'dark')}
    >
      <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false">
        <path
          d="M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5Z"
          fill={dark ? 'currentColor' : 'none'}
          stroke="currentColor"
          strokeWidth="2"
          strokeLinejoin="round"
        />
      </svg>
      Dark theme
    </button>
  );
}

function Footer() {
  const { data } = useCatalog();
  const sources = data?.seasons[0]?.sources ?? [];
  const updated = data?.updated_at ? new Date(data.updated_at) : null;
  return (
    <footer className={styles.footer}>
      <div className={styles.footerInner}>
        <p>
          Statistics from{' '}
          {sources.length > 0
            ? sources.map((s, i) => (
                <span key={s.url}>
                  {i > 0 && (i === sources.length - 1 ? ' and ' : ', ')}
                  <a href={s.url}>{s.name}</a>
                </span>
              ))
            : 'public sources'}
          . Iceplot is not affiliated with the NHL or any team.
        </p>
        {updated && (
          <p>
            Last refreshed{' '}
            <time dateTime={updated.toISOString()}>
              {updated.toLocaleString('en-CA', { dateStyle: 'medium', timeStyle: 'short' })}
            </time>
          </p>
        )}
        <p>
          <Link to="/methodology">How the numbers work</Link>
        </p>
      </div>
    </footer>
  );
}

export function Layout() {
  const location = useLocation();
  const mainRef = useRef<HTMLElement>(null);
  const firstRender = useRef(true);

  // Move focus to the new page on client-side navigation, as a full page load would.
  useEffect(() => {
    if (firstRender.current) {
      firstRender.current = false;
      return;
    }
    mainRef.current?.focus();
  }, [location.pathname]);

  return (
    <>
      <a className={styles.skip} href="#main">
        Skip to content
      </a>
      <header className={styles.header}>
        <div className={styles.bar}>
          <Link to="/" className={styles.wordmark}>
            <Logo />
            Iceplot
          </Link>
          <nav className={styles.nav} aria-label="Main">
            <ul className={styles.navList}>
              {NAV.map((item) => (
                <li key={item.to}>
                  <NavLink to={item.to} className={() => styles.navLink}>
                    {item.label}
                  </NavLink>
                </li>
              ))}
            </ul>
          </nav>
          <ThemeToggle />
        </div>
      </header>
      <main id="main" ref={mainRef} tabIndex={-1} className={styles.main}>
        <Outlet />
      </main>
      <Footer />
    </>
  );
}
