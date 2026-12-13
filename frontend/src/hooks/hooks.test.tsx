import { act, render, renderHook } from '@testing-library/react';
import { useDebouncedValue } from './useDebouncedValue';
import { useDocumentTitle } from './useDocumentTitle';
import { useElementWidth } from './useElementWidth';

it('debounces values', () => {
  vi.useFakeTimers();
  const { result, rerender } = renderHook(({ v }) => useDebouncedValue(v, 200), {
    initialProps: { v: 'a' },
  });
  rerender({ v: 'ab' });
  expect(result.current).toBe('a');
  act(() => {
    vi.advanceTimersByTime(200);
  });
  expect(result.current).toBe('ab');
  vi.useRealTimers();
});

it('sets the document title', () => {
  renderHook(() => useDocumentTitle('Player card'));
  expect(document.title).toBe('Player card | Iceplot');
  renderHook(() => useDocumentTitle(''));
  expect(document.title).toBe('Iceplot');
});

it('measures element width', () => {
  function Probe() {
    const [ref, width] = useElementWidth<HTMLDivElement>();
    return <div ref={ref}>{width}</div>;
  }
  const { container } = render(<Probe />);
  expect(container).toHaveTextContent('960');
});
