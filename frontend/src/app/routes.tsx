import { redirect, type RouteObject } from 'react-router';
import { legacyBuilderSearch } from '../builder/describe';
import { Layout } from '../components/layout/Layout';
import { HomePage } from '../pages/HomePage';
import { NotFoundPage } from '../pages/NotFoundPage';
import { RouteError } from '../pages/RouteError';
import { Loading } from '../components/status/Status';

/*
 * The home page ships in the main bundle; every other page is its own chunk, loaded
 * on navigation (React Router waits for it, so there is no flash of empty content).
 */
export const routes: RouteObject[] = [
  {
    element: <Layout />,
    errorElement: <RouteError />,
    // Shown for the moment a lazily loaded page is fetched on first load.
    hydrateFallbackElement: <Loading label="Loading Iceplot…" />,
    children: [
      { index: true, element: <HomePage /> },
      {
        path: 'studio/card',
        lazy: async () => ({ Component: (await import('../pages/studio/CardStudio')).CardStudio }),
      },
      {
        path: 'studio/compare',
        lazy: async () => ({
          Component: (await import('../pages/studio/CompareStudio')).CompareStudio,
        }),
      },
      {
        path: 'make',
        lazy: async () => ({
          Component: (await import('../pages/builder/BuilderPage')).BuilderPage,
        }),
      },
      // The scatter and leaderboard studios became builder templates; old links and
      // saved charts still open, with their settings carried across.
      {
        path: 'studio/scatter',
        loader: ({ request }) =>
          redirect(`/make${legacyBuilderSearch('scatter', new URL(request.url).search)}`),
      },
      {
        path: 'studio/leaderboard',
        loader: ({ request }) =>
          redirect(`/make${legacyBuilderSearch('leaderboard', new URL(request.url).search)}`),
      },
      {
        path: 'methodology',
        lazy: async () => ({
          Component: (await import('../pages/MethodologyPage')).MethodologyPage,
        }),
      },
      {
        path: 'sign-in',
        lazy: async () => ({ Component: (await import('../pages/account/SignInPage')).SignInPage }),
      },
      // Accounts come from Google now, so there is nothing to sign up for; old links
      // to the sign-up page land on sign-in, keeping where they were headed.
      ...['sign-up', 'create-account', 'register'].map((path) => ({
        path,
        loader: ({ request }: { request: Request }) => {
          const next = new URL(request.url).searchParams.get('next');
          return redirect(next ? `/sign-in?next=${encodeURIComponent(next)}` : '/sign-in');
        },
      })),
      {
        path: 'my-charts',
        lazy: async () => ({
          Component: (await import('../pages/account/MyChartsPage')).MyChartsPage,
        }),
      },
      {
        path: 'account',
        lazy: async () => ({
          Component: (await import('../pages/account/AccountPage')).AccountPage,
        }),
      },
      { path: '*', element: <NotFoundPage /> },
    ],
  },
];
