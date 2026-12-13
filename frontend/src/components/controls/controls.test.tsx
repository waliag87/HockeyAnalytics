import { screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useState } from 'react';
import { expectNoAxeViolations } from '../../test/axe';
import { skaterMetrics } from '../../test/fixtures';
import { renderWithProviders } from '../../test/render';
import { NumberField, SegmentedField, SelectField } from './fields';
import { MetricChecklist } from './MetricChecklist';
import { PlayerCombobox } from './PlayerCombobox';

describe('SelectField', () => {
  it('is labelled, reports changes and supports option groups', async () => {
    const onChange = vi.fn();
    const { container } = renderWithProviders(
      <SelectField
        label="X axis"
        value="b"
        onChange={onChange}
        groups={[
          {
            label: 'Group',
            options: [
              { value: 'a', label: 'Alpha' },
              { value: 'b', label: 'Beta' },
            ],
          },
        ]}
        hint="Pick one."
      />,
    );
    const select = screen.getByRole('combobox', { name: 'X axis' });
    expect(select).toHaveAccessibleDescription('Pick one.');
    await userEvent.selectOptions(select, 'Alpha');
    expect(onChange).toHaveBeenCalledWith('a');
    await expectNoAxeViolations(container);
  });
});

describe('SegmentedField', () => {
  it('is a labelled radio group', async () => {
    function Harness() {
      const [v, setV] = useState<'a' | 'b'>('a');
      return (
        <SegmentedField
          legend="Show"
          value={v}
          onChange={setV}
          options={[
            { value: 'a', label: 'Teams' },
            { value: 'b', label: 'Skaters' },
          ]}
        />
      );
    }
    const { container } = renderWithProviders(<Harness />);
    const group = screen.getByRole('group', { name: 'Show' });
    expect(group).toBeInTheDocument();
    await userEvent.click(screen.getByRole('radio', { name: 'Skaters' }));
    expect(screen.getByRole('radio', { name: 'Skaters' })).toBeChecked();
    await expectNoAxeViolations(container);
  });
});

describe('NumberField', () => {
  it('commits a clamped value after typing pauses', async () => {
    const onCommit = vi.fn();
    renderWithProviders(
      <NumberField
        label="Minimum minutes"
        value={100}
        onCommit={onCommit}
        min={0}
        max={500}
        suffix="min"
      />,
    );
    const input = screen.getByRole('spinbutton', { name: 'Minimum minutes' });
    await userEvent.clear(input);
    await userEvent.type(input, '900');
    await waitFor(() => expect(onCommit).toHaveBeenCalledWith(500));
    expect(onCommit).toHaveBeenCalledTimes(1);
  });

  it('restores the committed value on blur when the draft is empty', async () => {
    renderWithProviders(
      <NumberField label="Minimum minutes" value={100} onCommit={vi.fn()} min={0} max={500} />,
    );
    const input = screen.getByRole('spinbutton');
    await userEvent.clear(input);
    await userEvent.tab();
    expect(input).toHaveValue(100);
  });

  it('commits at once on Enter and when leaving the field', async () => {
    const onCommit = vi.fn();
    renderWithProviders(
      <NumberField label="Minimum minutes" value={100} onCommit={onCommit} min={0} max={500} />,
    );
    const input = screen.getByRole('spinbutton');
    await userEvent.clear(input);
    await userEvent.type(input, '250{Enter}');
    expect(onCommit).toHaveBeenCalledWith(250);
    await userEvent.clear(input);
    await userEvent.type(input, '-5');
    await userEvent.tab();
    expect(onCommit).toHaveBeenLastCalledWith(0);
    expect(input).toHaveValue(0);
  });

  it('shows a new value set from outside', () => {
    const { rerender } = renderWithProviders(
      <NumberField label="Minimum minutes" value={100} onCommit={vi.fn()} min={0} max={500} />,
    );
    rerender(
      <NumberField label="Minimum minutes" value={430} onCommit={vi.fn()} min={0} max={500} />,
    );
    expect(screen.getByRole('spinbutton')).toHaveValue(430);
  });
});

describe('MetricChecklist', () => {
  it('toggles metrics in catalog order and caps the selection', async () => {
    const onChange = vi.fn();
    const { container, rerender } = renderWithProviders(
      <MetricChecklist
        legend="Metrics"
        metrics={skaterMetrics}
        selected={['xgf_pct']}
        onChange={onChange}
        max={2}
      />,
    );
    await userEvent.click(screen.getByRole('checkbox', { name: /Points per 60/ }));
    expect(onChange).toHaveBeenCalledWith(['points_per60', 'xgf_pct']);
    expect(screen.getByRole('group', { name: 'Metrics' })).toHaveAccessibleDescription(
      '1 of 2 chosen.',
    );
    rerender(
      <MetricChecklist
        legend="Metrics"
        metrics={skaterMetrics}
        selected={['points', 'xgf_pct']}
        onChange={onChange}
        max={2}
      />,
    );
    expect(screen.getByRole('checkbox', { name: /Goals per 60/ })).toBeDisabled();
    expect(screen.getByRole('checkbox', { name: /^Points \(P\)/ })).toBeEnabled();
    expect(screen.getByText(/Clear one to add another/)).toBeInTheDocument();
    await expectNoAxeViolations(container);
  });
});

describe('PlayerCombobox', () => {
  it('searches, navigates with the keyboard and selects', async () => {
    const onSelect = vi.fn();
    const { container } = renderWithProviders(
      <PlayerCombobox label="Player" season={2026} onSelect={onSelect} exclude={[8478483]} />,
    );
    const input = screen.getByRole('combobox', { name: 'Player' });
    expect(input).toHaveAttribute('aria-expanded', 'false');
    await userEvent.type(input, 'stutz');
    const listbox = await screen.findByRole('listbox', { name: 'Player results' });
    expect(input).toHaveAttribute('aria-expanded', 'true');
    await waitFor(() => expect(screen.getByRole('status')).toHaveTextContent('1 player found'));
    await userEvent.keyboard('{ArrowDown}');
    const option = screen.getByRole('option', { name: /Tim Stützle/ });
    expect(option).toHaveAttribute('aria-selected', 'true');
    expect(input).toHaveAttribute('aria-activedescendant', option.id);
    await expectNoAxeViolations(container);
    await userEvent.keyboard('{Enter}');
    expect(onSelect).toHaveBeenCalledWith(expect.objectContaining({ id: 8482116 }));
    expect(input).toHaveValue('');
    expect(listbox).not.toBeVisible();
  });

  it('hides excluded players and closes on Escape', async () => {
    renderWithProviders(
      <PlayerCombobox label="Player" season={2026} onSelect={vi.fn()} exclude={[8478483]} />,
    );
    const input = screen.getByRole('combobox');
    await userEvent.type(input, 'mitch');
    await waitFor(() =>
      expect(screen.getByRole('status')).toHaveTextContent('No players match “mitch”.'),
    );
    await userEvent.keyboard('{Escape}');
    expect(input).toHaveAttribute('aria-expanded', 'false');
    await userEvent.keyboard('{Escape}');
    expect(input).toHaveValue('');
  });

  it('selects with the mouse', async () => {
    const onSelect = vi.fn();
    renderWithProviders(<PlayerCombobox label="Player" season={2026} onSelect={onSelect} />);
    await userEvent.type(screen.getByRole('combobox'), 'connor');
    await userEvent.click(await screen.findByRole('option', { name: /Connor McDavid/ }));
    expect(onSelect).toHaveBeenCalledWith(expect.objectContaining({ id: 8478402 }));
  });
});
