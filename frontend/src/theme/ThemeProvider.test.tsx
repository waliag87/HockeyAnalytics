import { act, render, screen } from '@testing-library/react';
import { ThemeProvider } from './ThemeProvider';
import { useTheme } from './useTheme';

function Probe() {
  const { mode, explicit, setMode, chart } = useTheme();
  return (
    <button type="button" onClick={() => setMode(mode === 'dark' ? 'light' : 'dark')}>
      {mode} {String(explicit)} {chart.surface}
    </button>
  );
}

it('follows the system until the user chooses, then persists the choice', () => {
  render(
    <ThemeProvider>
      <Probe />
    </ThemeProvider>,
  );
  const button = screen.getByRole('button');
  expect(button).toHaveTextContent('light false #ffffff');
  act(() => button.click());
  expect(button).toHaveTextContent('dark true #112338');
  expect(document.documentElement.dataset.theme).toBe('dark');
  expect(localStorage.getItem('iceplot-theme')).toBe('dark');
});

it('restores a saved theme', () => {
  localStorage.setItem('iceplot-theme', 'dark');
  render(
    <ThemeProvider>
      <Probe />
    </ThemeProvider>,
  );
  expect(screen.getByRole('button')).toHaveTextContent('dark true');
});

it('throws a helpful error outside the provider', () => {
  const spy = vi.spyOn(console, 'error').mockImplementation(() => undefined);
  expect(() => render(<Probe />)).toThrow(/ThemeProvider/);
  spy.mockRestore();
});
