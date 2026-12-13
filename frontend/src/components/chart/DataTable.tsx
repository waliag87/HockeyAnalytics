import styles from './DataTable.module.css';

export interface Column<Row> {
  key: string;
  header: string;
  /** Spoken header, when the visible one is an abbreviation. */
  title?: string;
  numeric?: boolean;
  /** The first column names the row and is marked as a row header. */
  rowHeader?: boolean;
  cell: (row: Row) => string;
}

interface Props<Row> {
  caption: string;
  columns: readonly Column<Row>[];
  rows: readonly Row[];
  rowKey: (row: Row) => string;
}

/** A semantic data table: the accessible twin of every chart. */
export function DataTable<Row>({ caption, columns, rows, rowKey }: Props<Row>) {
  return (
    <table className={styles.table}>
      <caption>{caption}</caption>
      <thead>
        <tr>
          {columns.map((c) => (
            <th key={c.key} scope="col" className={c.numeric ? styles.num : undefined}>
              {c.title ? <abbr title={c.title}>{c.header}</abbr> : c.header}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {rows.map((row) => (
          <tr key={rowKey(row)}>
            {columns.map((c) =>
              c.rowHeader ? (
                <th key={c.key} scope="row">
                  {c.cell(row)}
                </th>
              ) : (
                <td key={c.key} className={c.numeric ? styles.num : undefined}>
                  {c.cell(row)}
                </td>
              ),
            )}
          </tr>
        ))}
      </tbody>
    </table>
  );
}
