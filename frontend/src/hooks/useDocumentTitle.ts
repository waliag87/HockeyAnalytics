import { useEffect } from 'react';

/** Sets a descriptive document title, which screen readers announce on navigation. */
export function useDocumentTitle(title: string): void {
  useEffect(() => {
    document.title = title ? `${title} | Iceplot` : 'Iceplot';
  }, [title]);
}
