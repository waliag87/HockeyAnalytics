import { useId, useState, type KeyboardEvent } from 'react';
import { usePlayerSearch } from '../../api/queries';
import type { PlayerInfo } from '../../api/types';
import { useDebouncedValue } from '../../hooks/useDebouncedValue';
import styles from './controls.module.css';

interface Props {
  label: string;
  season: number;
  onSelect: (player: PlayerInfo) => void;
  /** Players already chosen; they are not offered again. */
  exclude?: readonly number[];
  hint?: string;
  disabled?: boolean;
  /**
   * The name of the player the field currently stands for (a single-choice field such
   * as the card's player). Shown while the field is idle, and selected on focus so
   * typing replaces it.
   */
  selected?: string | undefined;
}

const POSITION_NAMES: Record<PlayerInfo['position'], string> = {
  C: 'Centre',
  L: 'Left wing',
  R: 'Right wing',
  D: 'Defence',
};

/**
 * Player search following the WAI-ARIA 1.2 editable combobox with list autocomplete:
 * focus stays in the input, the highlighted option is conveyed with
 * aria-activedescendant, and result counts are announced politely.
 */
export function PlayerCombobox({
  label,
  season,
  onSelect,
  exclude = [],
  hint,
  disabled = false,
  selected,
}: Props) {
  const id = useId();
  const listId = `${id}-list`;
  const hintId = `${id}-hint`;
  const statusId = `${id}-status`;
  const [text, setText] = useState('');
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(-1);
  const [editing, setEditing] = useState(false);
  const query = useDebouncedValue(text, 150);
  const search = usePlayerSearch(season, query);

  const results = (search.data?.results ?? []).filter((p) => !exclude.includes(p.id));
  const searching = query.trim().length >= 2 && query !== selected;
  const expanded = open && searching && !search.isPending;

  const choose = (player: PlayerInfo) => {
    onSelect(player);
    setText(selected === undefined ? '' : player.name);
    setOpen(false);
    setActive(-1);
  };

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    switch (event.key) {
      case 'ArrowDown':
        event.preventDefault();
        setOpen(true);
        setActive((i) => (results.length === 0 ? -1 : (i + 1) % results.length));
        break;
      case 'ArrowUp':
        event.preventDefault();
        setOpen(true);
        setActive((i) => (results.length === 0 ? -1 : (i - 1 + results.length) % results.length));
        break;
      case 'Enter': {
        const player = results[active];
        if (expanded && player) {
          event.preventDefault();
          choose(player);
        }
        break;
      }
      case 'Escape':
        if (expanded) {
          event.preventDefault();
          setOpen(false);
          setActive(-1);
        } else {
          setText(selected ?? '');
        }
        break;
    }
  };

  let status = '';
  if (expanded) {
    status =
      results.length === 0
        ? `No players match “${query.trim()}”.`
        : `${results.length} ${results.length === 1 ? 'player' : 'players'} found. Use the arrow keys to choose.`;
  }

  return (
    <div className={styles.field}>
      <label className={styles.label} htmlFor={id}>
        {label}
      </label>
      <div className={styles.combo}>
        <input
          id={id}
          className={styles.input}
          type="text"
          role="combobox"
          autoComplete="off"
          spellCheck={false}
          placeholder="Type a name"
          disabled={disabled}
          aria-autocomplete="list"
          aria-expanded={expanded}
          aria-controls={listId}
          aria-activedescendant={expanded && active >= 0 ? `${id}-opt-${active}` : undefined}
          aria-describedby={hint ? hintId : undefined}
          value={editing || selected === undefined ? text : selected}
          onChange={(e) => {
            setText(e.target.value);
            setOpen(true);
            setActive(-1);
          }}
          onKeyDown={onKeyDown}
          onBlur={() => {
            setOpen(false);
            setEditing(false);
          }}
          onFocus={(e) => {
            setEditing(true);
            if (selected === undefined) {
              setOpen(true);
            } else {
              setText(selected);
              e.currentTarget.select();
            }
          }}
        />
        <ul
          id={listId}
          role="listbox"
          aria-label={`${label} results`}
          className={styles.listbox}
          hidden={!expanded}
        >
          {results.map((player, index) => (
            // Keyboard selection happens on the input through aria-activedescendant,
            // which jsx-a11y cannot see; clicking an option is the pointer equivalent.
            // eslint-disable-next-line jsx-a11y/click-events-have-key-events -- see above
            <li
              key={player.id}
              id={`${id}-opt-${index}`}
              role="option"
              aria-selected={index === active}
              className={styles.option}
              // Prevent the input from blurring before the click registers.
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => choose(player)}
            >
              <span>{player.name}</span>
              <span className={styles.optionMeta}>
                {player.team}, {POSITION_NAMES[player.position]}
              </span>
            </li>
          ))}
          {results.length === 0 && (
            <li role="presentation" className={styles.empty}>
              No players match.
            </li>
          )}
        </ul>
      </div>
      {hint && (
        <p id={hintId} className={styles.hint}>
          {hint}
        </p>
      )}
      <p id={statusId} role="status" className="visually-hidden">
        {status}
      </p>
    </div>
  );
}
