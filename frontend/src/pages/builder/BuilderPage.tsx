import { useEffect, useId, useMemo, useRef, useState, type ReactNode } from 'react';
import { Link, useLocation } from 'react-router';
import type { Catalog, Entity } from '../../api/types';
import { ChartFrame } from '../../components/chart/ChartFrame';
import { SegmentedField, SelectField } from '../../components/controls/fields';
import { PlayerCombobox } from '../../components/controls/PlayerCombobox';
import { Marker } from '../../charts/markers';
import { SHAPES } from '../../charts/shapes';
import { EmptyState, ErrorState, Loading } from '../../components/status/Status';
import { useDocumentTitle } from '../../hooks/useDocumentTitle';
import { metricsFor } from '../../lib/chartState';
import { chartTheme } from '../../theme/chartTheme';
import { useTheme } from '../../theme/useTheme';
import { BuilderBar } from '../../builder/charts/BuilderBar';
import { BuilderDistribution } from '../../builder/charts/BuilderDistribution';
import { BuilderHeatmap } from '../../builder/charts/BuilderHeatmap';
import { BuilderScatter } from '../../builder/charts/BuilderScatter';
import { BuilderTrend } from '../../builder/charts/BuilderTrend';
import { barCapacity, gridCapacity } from '../../builder/charts/layout';
import { barRows, heatmapRows, swarmGroups, trendData } from '../../builder/charts/model';
import { headerLayout, wantsCompactHeader } from '../../charts/header';
import { focusPaint } from '../../builder/charts/common';
import { ChartIcon } from '../../builder/ChartIcon';
import { MetricField } from '../../builder/controls/MetricField';
import { MetricListField } from '../../builder/controls/MetricListField';
import { useFrame, useTrendFrames, type Frame } from '../../builder/data';
import { autoDescription, autoTitle, entityNoun, seasonLine } from '../../builder/describe';
import {
  ARTBOARDS,
  BUILDER_CHARTS,
  COUNTS,
  MAX_HEATMAP_METRICS,
  MAX_PICKS,
  MAX_TREND_LINES,
  defaultsFor,
  readBuilder,
  slotsOf,
  writeBuilder,
  type Artboard,
  type Background,
  type BuilderChart,
} from '../../builder/spec';
import { TEMPLATE_GROUPS } from '../../builder/templates';
import { BaseControls, CatalogGate, ChipList } from '../studio/shared';
import { POSITION_OPTIONS } from '../studio/options';
import { useUrlState } from '../studio/useUrlState';
import { BuilderTable } from './BuilderTable';
import styles from './Builder.module.css';

const CHART_NAMES: Record<BuilderChart, { name: string; hint: string }> = {
  scatter: { name: 'Scatter', hint: 'Scatter plot: two metrics against each other' },
  bar: { name: 'Bars', hint: 'Ranked bars: the top or bottom in one metric' },
  distribution: { name: 'Swarm', hint: 'Beeswarm: where everyone sits in one metric' },
  trend: { name: 'Trend', hint: 'Trend: one metric across seasons' },
  heatmap: { name: 'Grid', hint: 'Percentile grid: many metrics at a glance' },
};

function Section({ title, children }: { title: string; children: ReactNode }) {
  const id = useId();
  return (
    <section className={styles.section} aria-labelledby={id}>
      <h2 id={id} className={styles.sectionTitle}>
        {title}
      </h2>
      <div className={styles.sectionBody}>{children}</div>
    </section>
  );
}

/** A text input that commits on blur or Enter, so trimming never eats a typed space. */
function DraftField({
  label,
  value,
  placeholder,
  onCommit,
  hint,
  multiline = false,
}: {
  label: string;
  value: string | null;
  placeholder: string;
  onCommit: (value: string | null) => void;
  hint?: string;
  multiline?: boolean;
}) {
  const id = useId();
  const [draft, setDraft] = useState(value ?? '');
  const commit = () => onCommit(draft.trim() ? draft.trim() : null);
  const shared = {
    id,
    className: styles.textInput,
    value: draft,
    placeholder,
    maxLength: 140,
    'aria-describedby': hint ? `${id}-hint` : undefined,
    onBlur: commit,
  };
  return (
    <div className={styles.field}>
      <label className={styles.fieldLabel} htmlFor={id}>
        {label}
      </label>
      {multiline ? (
        <textarea {...shared} rows={2} onChange={(e) => setDraft(e.target.value)} />
      ) : (
        <input
          {...shared}
          type="text"
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') commit();
            if (e.key === 'Escape') setDraft(value ?? '');
          }}
        />
      )}
      {hint && (
        <p id={`${id}-hint`} className={styles.fieldHint}>
          {hint}
        </p>
      )}
    </div>
  );
}

function ChartTypePicker({
  value,
  onChange,
}: {
  value: BuilderChart;
  onChange: (chart: BuilderChart) => void;
}) {
  const name = useId();
  return (
    <fieldset className={styles.types}>
      <legend className="visually-hidden">Chart type</legend>
      {BUILDER_CHARTS.map((chart) => (
        <label key={chart} className={styles.type} title={CHART_NAMES[chart].hint}>
          <input
            type="radio"
            name={name}
            value={chart}
            checked={value === chart}
            onChange={() => onChange(chart)}
          />
          <span className={styles.typeIcon}>
            <ChartIcon kind={chart} />
          </span>
          <span className={styles.typeName}>{CHART_NAMES[chart].name}</span>
        </label>
      ))}
    </fieldset>
  );
}

/** Names for picked ids, from whatever data is loaded. */
function useNames(catalog: Catalog, frames: readonly Frame[]) {
  return useMemo(() => {
    const names = new Map<string, string>();
    for (const t of catalog.teams) names.set(t.code, t.name);
    for (const f of frames) for (const e of f.population) names.set(e.id, e.name);
    return names;
  }, [catalog, frames]);
}

function BuilderBody({ catalog }: { catalog: Catalog }) {
  const [spec, update] = useUrlState(catalog, readBuilder, writeBuilder);
  const [sheetOpen, setSheetOpen] = useState(false);
  const editRef = useRef<HTMLButtonElement>(null);
  const doneRef = useRef<HTMLButtonElement>(null);
  // Set when the person opens or closes the sheet, so focus follows them once the
  // sheet (or the button behind it) has rendered; never on first load.
  const sheetToggled = useRef(false);
  useEffect(() => {
    if (!sheetToggled.current) return;
    sheetToggled.current = false;
    (sheetOpen ? doneRef : editRef).current?.focus();
  }, [sheetOpen]);
  const toggleSheet = (open: boolean) => {
    sheetToggled.current = true;
    setSheetOpen(open);
  };
  // Escape closes the settings sheet and returns focus to the button that opened it.
  useEffect(() => {
    if (!sheetOpen) return;
    const onKey = (event: globalThis.KeyboardEvent) => {
      if (event.key === 'Escape') toggleSheet(false);
    };
    document.addEventListener('keydown', onKey);
    return () => document.removeEventListener('keydown', onKey);
  }, [sheetOpen]);
  const defs = metricsFor(catalog, spec.entity);
  const slots = useMemo(() => slotsOf(spec, defs), [spec, defs]);
  const single = useFrame(spec, catalog, slots);
  const trend = useTrendFrames(spec, catalog, slots);
  const isTrend = spec.chart === 'trend';
  const frames = useMemo(
    () => (isTrend ? trend.frames : single.frame ? [single.frame] : []),
    [isTrend, trend.frames, single.frame],
  );
  const names = useNames(catalog, frames);
  const site = useTheme();
  const theme = chartTheme(spec.background === 'auto' ? site.mode : spec.background);
  const paint = focusPaint(spec.picks, theme);
  const highlight = new Set(spec.picks);
  const artboard = ARTBOARDS[spec.artboard];
  const maxPicks = isTrend ? MAX_TREND_LINES : MAX_PICKS;
  const pickNames = spec.picks.map((id) => names.get(id) ?? `Player ${id}`);
  const title = spec.title ?? autoTitle(spec, slots, pickNames);
  useDocumentTitle(title);

  const togglePick = (id: string) =>
    update({
      picks: highlight.has(id)
        ? spec.picks.filter((p) => p !== id)
        : [...spec.picks, id].slice(-maxPicks),
    });

  const chartSlot = (id: string | null) => (id ? (slots.find((s) => s.id === id) ?? null) : null);
  const main = chartSlot(
    spec.chart === 'scatter'
      ? spec.x
      : spec.chart === 'heatmap'
        ? (spec.metrics[0] ?? null)
        : spec.metric,
  );

  // Size and background sit by the download button on wide screens, where they decide
  // what downloads, and in the settings sheet on small ones.
  const canvasControls = (where: 'toolbar' | 'rail') => (
    <>
      <SelectField<Artboard>
        label="Size"
        value={spec.artboard}
        onChange={(artboard) => update({ artboard })}
        options={(Object.keys(ARTBOARDS) as Artboard[]).map((a) => ({
          value: a,
          label: ARTBOARDS[a].label,
        }))}
        compact={where === 'toolbar'}
      />
      <SelectField<Background>
        label="Background"
        value={spec.background}
        onChange={(background) => update({ background })}
        options={[
          { value: 'auto', label: 'Match site' },
          { value: 'light', label: 'Light' },
          { value: 'dark', label: 'Dark' },
        ]}
        compact={where === 'toolbar'}
      />
    </>
  );

  // ---- Output -------------------------------------------------------------
  let output: ReactNode;
  // Set when a fixed artboard holds fewer rows than were asked for.
  let capacityNote: string | null = null;
  const query = isTrend ? trend : single;
  const frame = single.frame;
  if (query.error) {
    output = <ErrorState error={query.error} onRetry={() => void query.refetch()} />;
  } else if (!main || (isTrend ? trend.frames.length === 0 && trend.isPending : !frame)) {
    output = <Loading label="Loading the data…" />;
  } else if (!isTrend && frame && frame.entries.length === 0) {
    output = (
      <EmptyState title="Nothing matches these settings">
        <p>Lower the minimum ice time, or choose more positions or teams.</p>
        <p className={styles.emptyActions}>
          {spec.minToi !== null && (
            <button type="button" className={styles.quiet} onClick={() => update({ minToi: null })}>
              Use the suggested minimum
            </button>
          )}
          {(spec.position !== 'all' || spec.teams.length > 0) && (
            <button
              type="button"
              className={styles.quiet}
              onClick={() => update({ position: 'all', teams: [] })}
            >
              Show every position and team
            </button>
          )}
        </p>
      </EmptyState>
    );
  } else {
    const seasons = frames.map((f) => f.seasonLabel);
    const trendSeries = isTrend
      ? trendData(trend.frames, main, spec.scale, spec.picks, MAX_TREND_LINES)
      : null;
    const shown = isTrend
      ? (trend.frames.at(-1)?.population.length ?? 0)
      : (frame?.entries.length ?? 0);
    const subtitles = [
      spec.subtitle ??
        autoDescription(
          spec,
          slots,
          shown,
          frames.at(-1)?.minToi ?? null,
          trendSeries?.leaders ?? false,
        ),
      seasonLine(catalog, spec, seasons),
    ];
    const sources = frames.at(-1)?.sources ?? [];
    // Row charts fit their rows to a fixed artboard rather than outgrowing it.
    const fixedHeader =
      artboard.width && artboard.height
        ? headerLayout(artboard.width, title, subtitles, {
            compact: wantsCompactHeader(artboard.width, artboard.height),
          })
        : null;
    let bars =
      spec.chart === 'bar' && frame
        ? barRows(frame.entries, main, spec.scale, spec.order, spec.count, highlight)
        : [];
    if (spec.chart === 'bar' && frame && fixedHeader && artboard.height) {
      let count = spec.count;
      const jumps = (rows: typeof bars) =>
        rows.filter((r, i) => i > 0 && Math.abs(r.rank - (rows[i - 1]?.rank ?? 0)) > 1).length;
      while (count > 3 && bars.length > barCapacity(artboard.height, fixedHeader, jumps(bars))) {
        count -= 1;
        bars = barRows(frame.entries, main, spec.scale, spec.order, count, highlight);
      }
      if (count < spec.count)
        capacityNote = `${artboard.label} fits ${count} bars. Choose Article to show all ${spec.count}.`;
    }
    let gridRows =
      spec.chart === 'heatmap' && frame
        ? heatmapRows(frame.entries, slots, spec.picks, spec.count)
        : [];
    if (spec.chart === 'heatmap' && fixedHeader && artboard.width && artboard.height) {
      const fits = gridCapacity(artboard.width, artboard.height, fixedHeader, gridRows, slots);
      if (gridRows.length > fits) {
        capacityNote = `${artboard.label} fits ${fits} rows. Choose Article to show all ${gridRows.length}.`;
        gridRows = gridRows.slice(0, fits);
      }
    }
    const base = {
      id: 'builder-chart',
      title,
      subtitles,
      sources,
      theme,
      highlight,
      paint,
      onToggle: togglePick,
    };
    const render = (width: number): ReactNode => {
      // A preview fitted to a narrow screen grows to its content; the export keeps
      // the artboard's exact height.
      const sized = {
        ...base,
        height: width === artboard.width ? (artboard.height ?? undefined) : undefined,
      };
      switch (spec.chart) {
        case 'scatter': {
          const x = chartSlot(spec.x);
          const y = chartSlot(spec.y);
          if (!frame || !x || !y) return null;
          return (
            <BuilderScatter
              {...sized}
              width={width}
              entries={frame.entries}
              x={x}
              y={y}
              size={chartSlot(spec.size)}
              colorBy={spec.colorBy}
              color={chartSlot(spec.color)}
              fit={spec.fit}
              medians={frame.medians}
              labelAll={spec.entity === 'teams'}
            />
          );
        }
        case 'bar':
          return frame ? (
            <BuilderBar
              {...sized}
              width={width}
              rows={bars}
              slot={main}
              scale={spec.scale}
              median={frame.medians[main.id] ?? null}
            />
          ) : null;
        case 'distribution':
          return frame ? (
            <BuilderDistribution
              {...sized}
              width={width}
              groups={swarmGroups(
                frame.entries,
                spec.entity === 'skaters' && spec.position === 'all',
              )}
              slot={main}
            />
          ) : null;
        case 'trend':
          return trendSeries ? (
            <BuilderTrend
              {...sized}
              width={width}
              data={trendSeries}
              slot={main}
              scale={spec.scale}
            />
          ) : null;
        case 'heatmap':
          return frame ? (
            <BuilderHeatmap
              {...sized}
              width={width}
              rows={gridRows}
              slots={slots}
              scale={spec.scale}
            />
          ) : null;
      }
    };
    output = (
      <ChartFrame
        kind="builder"
        title={title}
        tools={<div className={styles.toolbarCanvas}>{canvasControls('toolbar')}</div>}
        busy={query.isFetching}
        layoutWidth={artboard.width ?? undefined}
        layoutHeight={artboard.height ?? undefined}
        caption={artboard.width ? `${artboard.label}. ${artboard.note}` : undefined}
        exportWidth={artboard.width ? artboard.width * 2 : undefined}
        table={
          <BuilderTable
            spec={spec}
            title={title}
            slots={slots}
            frame={frame}
            trend={trendSeries}
            main={main}
          />
        }
      >
        {render}
      </ChartFrame>
    );
  }

  // ---- Settings -----------------------------------------------------------
  const isTeams = spec.entity === 'teams';
  const defaults = defaultsFor(spec.entity);
  const focusLabel =
    spec.chart === 'trend' ? 'Lines' : spec.chart === 'heatmap' ? 'Rows' : 'Highlight';
  const focusHint =
    spec.chart === 'trend'
      ? `Up to ${MAX_TREND_LINES} lines. With none, the latest season's top three are shown.`
      : spec.chart === 'heatmap'
        ? `Pick rows yourself, or leave this empty for the top ${spec.count}.`
        : 'The first four picks get their own colours; everyone else stays in the background.';
  const encode = (() => {
    switch (spec.chart) {
      case 'scatter':
        return (
          <>
            <MetricField
              label="X axis"
              defs={defs}
              value={spec.x}
              onChange={(x) => update({ x })}
            />
            <MetricField
              label="Y axis"
              defs={defs}
              value={spec.y}
              onChange={(y) => update({ y })}
            />
            <button
              type="button"
              className={styles.quiet}
              onClick={() => update({ x: spec.y, y: spec.x })}
            >
              Swap X and Y
            </button>
          </>
        );
      case 'heatmap':
        return (
          <>
            <MetricListField
              legend="Columns"
              defs={defs}
              value={spec.metrics}
              onChange={(metrics) => update({ metrics })}
              max={MAX_HEATMAP_METRICS}
            />
            <SegmentedField
              legend="Cells show"
              value={spec.scale}
              onChange={(scale) => update({ scale })}
              options={[
                { value: 'value', label: 'Values' },
                { value: 'percentile', label: 'Percentiles' },
              ]}
            />
            <SelectField
              label="Rows"
              value={String(spec.count)}
              onChange={(n) => update({ count: Number(n) })}
              options={COUNTS.map((n) => ({ value: String(n), label: `Top ${n}` }))}
              hint="Used when no rows are picked below."
            />
            {capacityNote && <p className={styles.fieldHint}>{capacityNote}</p>}
          </>
        );
      default:
        return (
          <>
            <MetricField
              label="Metric"
              defs={defs}
              value={spec.metric}
              onChange={(metric) => update({ metric })}
            />
            {(spec.chart === 'bar' || spec.chart === 'trend') && (
              <SegmentedField
                legend="Show"
                value={spec.scale}
                onChange={(scale) => update({ scale })}
                options={[
                  { value: 'value', label: 'Values' },
                  { value: 'percentile', label: 'Percentiles' },
                ]}
              />
            )}
            {spec.chart === 'bar' && (
              <div className={styles.pair}>
                <SelectField
                  label="Bars"
                  value={String(spec.count)}
                  onChange={(n) => update({ count: Number(n) })}
                  options={COUNTS.map((n) => ({ value: String(n), label: String(n) }))}
                />
                <SelectField
                  label="Order"
                  value={spec.order}
                  onChange={(order) => update({ order })}
                  options={[
                    { value: 'desc', label: 'Top' },
                    { value: 'asc', label: 'Bottom' },
                  ]}
                />
              </div>
            )}
            {spec.chart === 'bar' && capacityNote && (
              <p className={styles.fieldHint}>{capacityNote}</p>
            )}
          </>
        );
    }
  })();

  // Scatter extras: size, colour and the fit line.
  const encodings =
    spec.chart === 'scatter' ? (
      <>
        <MetricField
          label="Size"
          optional
          defs={defs}
          value={spec.size ?? ''}
          onChange={(size) => update({ size: size || null })}
          hint="Optional. Bigger points mean more."
        />
        <SelectField
          label="Colour"
          value={spec.colorBy}
          onChange={(colorBy) =>
            update({
              colorBy,
              color: colorBy === 'metric' ? (spec.color ?? defaults.metric) : null,
            })
          }
          options={[
            { value: 'none', label: 'Focus only' },
            ...(isTeams ? [] : [{ value: 'position' as const, label: 'Position' }]),
            { value: 'metric', label: 'A metric (by percentile)' },
          ]}
        />
        {spec.colorBy === 'metric' && (
          <MetricField
            label="Colour metric"
            defs={defs}
            value={spec.color ?? defaults.metric}
            onChange={(color) => update({ color })}
          />
        )}
        <label className={styles.check}>
          <input
            type="checkbox"
            checked={spec.fit}
            onChange={(e) => update({ fit: e.target.checked })}
          />
          <span>Line of best fit</span>
        </label>
      </>
    ) : null;

  const teamOptions = catalog.teams.map((t) => ({ value: t.code, label: t.name }));
  const settings = (
    <>
      <Section title="Chart type">
        <ChartTypePicker value={spec.chart} onChange={(chart) => update({ chart })} />
      </Section>
      <Section title="Data">
        <SegmentedField<Entity>
          legend="Show"
          value={spec.entity}
          onChange={(entity) =>
            update({ entity, picks: [], teams: [], size: null, colorBy: 'none', color: null })
          }
          options={[
            { value: 'skaters', label: 'Skaters' },
            { value: 'teams', label: 'Teams' },
          ]}
        />
        <BaseControls catalog={catalog} state={spec} onChange={update} showMinToi={!isTeams} />
      </Section>
      <Section
        title={
          spec.chart === 'scatter'
            ? 'Axes'
            : spec.chart === 'heatmap'
              ? 'What to show'
              : spec.chart === 'bar'
                ? 'What to rank'
                : 'What to show'
        }
      >
        {encode}
      </Section>
      {encodings && <Section title="Size and colour">{encodings}</Section>}
      {!isTeams && (
        <Section title="Filter">
          <SelectField
            label="Positions"
            value={spec.position}
            onChange={(position) => update({ position })}
            options={POSITION_OPTIONS}
          />
          <SelectField
            label="Teams"
            value=""
            onChange={(code) => code && update({ teams: [...new Set([...spec.teams, code])] })}
            options={[
              { value: '', label: spec.teams.length ? 'Add another team' : 'Every team' },
              ...teamOptions.filter((t) => !spec.teams.includes(t.value)),
            ]}
          />
          <ChipList
            label="Teams shown"
            items={spec.teams.map((code) => ({ id: code, label: names.get(code) ?? code }))}
            onRemove={(code) => update({ teams: spec.teams.filter((t) => t !== code) })}
          />
        </Section>
      )}
      <Section title={focusLabel}>
        {isTeams ? (
          <SelectField
            label={spec.chart === 'trend' ? 'Add a line' : 'Add a team'}
            value=""
            onChange={(code) => code && togglePick(code)}
            options={[
              { value: '', label: 'Choose a team' },
              ...teamOptions.filter((t) => !highlight.has(t.value)),
            ]}
            hint={focusHint}
          />
        ) : (
          <PlayerCombobox
            label={spec.chart === 'trend' ? 'Add a line' : 'Add a player'}
            season={spec.season}
            exclude={spec.picks.map(Number)}
            onSelect={(player) => togglePick(String(player.id))}
            hint={focusHint}
          />
        )}
        <ChipList
          label={focusLabel}
          items={spec.picks.map((id, i) => ({
            id,
            label: names.get(id) ?? `Player ${id}`,
            swatch:
              i < 4 && spec.chart !== 'heatmap' ? (
                <svg className={styles.swatch} viewBox="0 0 14 14" aria-hidden="true">
                  <Marker
                    shape={spec.chart === 'trend' ? (SHAPES[i] ?? 'circle') : 'circle'}
                    x={7}
                    y={7}
                    size={10}
                    fill={paint.get(id) ?? theme.ink}
                    ring="none"
                  />
                </svg>
              ) : undefined,
          }))}
          onRemove={togglePick}
        />
        {spec.picks.length > 0 && (
          <button type="button" className={styles.quiet} onClick={() => update({ picks: [] })}>
            Clear all
          </button>
        )}
      </Section>
      <div className={styles.canvasSection}>
        <Section title="Canvas">
          <div className={styles.pair}>{canvasControls('rail')}</div>
          <p className={styles.fieldHint}>{ARTBOARDS[spec.artboard].note}</p>
        </Section>
      </div>
      <Section title="Text">
        <DraftField
          key={`title-${spec.title ?? ''}`}
          label="Title"
          value={spec.title}
          placeholder={autoTitle(spec, slots, pickNames)}
          onCommit={(t) => update({ title: t })}
          hint="Say what the chart shows. Leave empty for the automatic title."
        />
        <DraftField
          key={`sub-${spec.subtitle ?? ''}`}
          label="Subtitle"
          multiline
          value={spec.subtitle}
          placeholder="Automatic: what is plotted and for whom"
          onCommit={(subtitle) => update({ subtitle })}
        />
      </Section>
    </>
  );

  // The chart comes first in reading and tab order; the grid places the settings on
  // the left on wide screens. On small screens the settings open as a sheet over the
  // lower part of the screen, leaving the chart in view.
  return (
    <div className={styles.builder}>
      <h1 className="visually-hidden">Chart builder: {title}</h1>
      <section className={styles.main} aria-label="Chart">
        {output}
      </section>
      <aside
        id="builder-settings"
        className={styles.rail}
        aria-label="Chart settings"
        data-open={sheetOpen ? '' : undefined}
      >
        <div className={styles.railHead}>
          <Link to="/make" className={styles.back}>
            Templates
          </Link>
          <span className={styles.count}>
            {CHART_NAMES[spec.chart].name} of {entityNoun(spec)}
          </span>
          <button
            ref={doneRef}
            type="button"
            className={styles.sheetDone}
            onClick={() => toggleSheet(false)}
          >
            Done
          </button>
        </div>
        {settings}
      </aside>
      <div className={styles.mobileBar} hidden={sheetOpen}>
        <button
          ref={editRef}
          type="button"
          className={styles.mobileEdit}
          aria-expanded={sheetOpen}
          aria-controls="builder-settings"
          onClick={() => toggleSheet(true)}
        >
          Edit chart
        </button>
      </div>
    </div>
  );
}

function Templates() {
  useDocumentTitle('Make a chart');
  return (
    <div className={styles.gallery}>
      <header className={styles.galleryHead}>
        <h1>Make a chart</h1>
        <p>
          Start from a template, then change anything: chart type, metrics, filters, colours, text.
        </p>
      </header>
      {TEMPLATE_GROUPS.map((group) => (
        <section key={group.label} aria-labelledby={`tpl-${group.label}`} className={styles.group}>
          <h2 id={`tpl-${group.label}`}>{group.label}</h2>
          <ul className={styles.tiles}>
            {group.templates.map((t) => (
              <li key={t.id}>
                <Link to={t.to} className={styles.tile}>
                  <span className={styles.tileArt}>
                    <ChartIcon kind={t.icon} />
                  </span>
                  <span className={styles.tileTitle}>{t.title}</span>
                  <span className={styles.tileText}>{t.description}</span>
                </Link>
              </li>
            ))}
          </ul>
        </section>
      ))}
    </div>
  );
}

/** /make: the template gallery with no settings in the URL, the builder otherwise. */
export function BuilderPage() {
  const { search } = useLocation();
  if (!search) return <Templates />;
  return <CatalogGate>{(catalog) => <BuilderBody catalog={catalog} />}</CatalogGate>;
}
