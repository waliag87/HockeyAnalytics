import { useEffect, useRef } from 'react';
import { NavLink, Link, Outlet, useLocation } from 'react-router';
import { useSession } from '../../api/account';
import { useCatalog } from '../../api/queries';
import { useTheme } from '../../theme/useTheme';
import { Logo } from './Logo';
import styles from './Layout.module.css';

const NAV = [
  { to: '/studio/card', label: 'Player card' },
  { to: '/studio/compare', label: 'Compare' },
  { to: '/studio/scatter', label: 'Scatter' },
  { to: '/studio/leaderboard', label: 'Leaderboard' },
  { to: '/my-charts', label: 'My charts' },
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

function PersonIcon() {
  return (
    <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <circle cx="12" cy="8" r="4" fill="none" stroke="currentColor" strokeWidth="2" />
      <path
        d="M4 20c1.5-4 4.5-6 8-6s6.5 2 8 6"
        fill="none"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinecap="round"
      />
    </svg>
  );
}

/** "Sign in", or the signed-in username linking to the account page. */
function AccountLink() {
  const { data: user, isPending } = useSession();
  if (isPending) return null;
  return user ? (
    // The name starts with the visible text, so voice control users can say what they see.
    <NavLink
      to="/account"
      className={() => styles.account}
      aria-label={`${user.username}, account settings`}
    >
      <PersonIcon />
      <span className={styles.accountName}>{user.username}</span>
    </NavLink>
  ) : (
    <NavLink to="/sign-in" className={() => styles.account}>
      <PersonIcon />
      Sign in
    </NavLink>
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
          <div className={styles.tools}>
            <AccountLink />
            <ThemeToggle />
          </div>
        </div>
      </header>
      <main id="main" ref={mainRef} tabIndex={-1} className={styles.main}>
        <Outlet />
      </main>
      <Footer />
    </>
  );
}
