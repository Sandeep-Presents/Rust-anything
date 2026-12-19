import { PORTAL_URL } from '../../lib/pro'

const link = 'text-fg underline underline-offset-4 hover:text-rust'
const FAQ = [
  {
    q: 'Do I need Pro to verify a port?',
    a: (
      <>
        No. The free CLI records behavior, compares outputs and runs the gate. You can add any test input yourself.
        Pro adds specialist workflows for checking business rules and preparing a report. You still need to review changes and{' '}
        <a className={link} href="/verify">
          check the resulting behavior
        </a>
        .
      </>
    ),
  },
  {
    q: 'Does Pro work with Rustify?',
    a: (
      <>
        Yes. Save your key on Rustify's <b>Assess</b> page and click <b>Score with Pro</b> to see whether Rust is worth
        it for a project: a verdict, a realistic speedup range and the token cost of each plan. Function and file names
        stay on your computer.{' '}
        <a className={link} href="/pro/setup#rustify">
          Set it up
        </a>
        .
      </>
    ),
  },
  {
    q: 'Does a passing report mean the migration is complete?',
    a: (
      <>
        A pass covers the comparisons you ran. The report separates matches from accepted differences, skipped cases
        and missing evidence. Review the remaining risks, measure how often calls still use the original and{' '}
        <a className={link} href="/docs/guides/rollout">test your rollback plan</a> before switching traffic.
      </>
    ),
  },
  {
    q: 'Will Pro cover my dependencies?',
    a: (
      <>
        The hosted index covers npm and PyPI packages. Some packages have no direct Rust equivalent. If a specific
        dependency matters to your decision,{' '}
        <a className={link} href="mailto:hello@rustanything.ai?subject=Pro%20package%20coverage">
          ask about coverage
        </a>{' '}
        before subscribing.
      </>
    ),
  },
  {
    q: 'What does the Pro server receive?',
    a: (
      <>
        Your client sends the license key for authentication and tool arguments such as package names and search terms.
        The gap detector and report generator run locally. Keep recordings, database snapshots and license keys out
        of prompts and search terms. Your agent provider has its own data policies. Downloaded skills carry a short
        license reference in SKILL.md, never your name or email. The free CLI needs no account and sends nothing. See the{' '}
        <a className={link} href="/privacy">
          privacy page
        </a>
        .
      </>
    ),
  },
  {
    q: 'Who handles payment, tax and cancellation?',
    a: (
      <>
        Polar handles recurring payments and invoices. Review the plan, included tax and total on Polar before paying.
        Cancel from the billing link in your receipt or the{' '}
        <a className={link} href={PORTAL_URL}>
          customer portal
        </a>
        . Access continues through the paid period. For refund questions, email us with your order reference. See the{' '}
        <a className={link} href="/terms">
          terms
        </a>
        .
      </>
    ),
  },
]

export default function Faq() {
  return (
    <section id="faq" aria-labelledby="faq-title" className="mt-12">
      <h2 id="faq-title" className="font-display text-2xl font-semibold">
        Before you subscribe
      </h2>
      <div className="mt-4 divide-y divide-line border-y border-line">
        {FAQ.map(({ q, a }) => (
          <details key={q} className="group">
            <summary className="flex cursor-pointer items-center justify-between gap-4 py-4 font-medium hover:text-rust">
              {q}
              <span aria-hidden="true" className="text-muted group-open:rotate-45">
                +
              </span>
            </summary>
            <p className="max-w-2xl pb-5 text-[15px] leading-relaxed text-muted">{a}</p>
          </details>
        ))}
      </div>
      <div id="maintainers" className="mt-8">
        <h3 className="text-lg font-semibold">Open-source maintainers</h3>
        <p className="mt-2 text-sm leading-relaxed text-muted">
          Apply for 12 free months of Pro, renewable while you qualify. You need one of the following.
        </p>
        <ul className="my-3 list-disc space-y-1 ps-5 text-sm text-muted marker:text-rust">
          <li>A repository you maintain with at least 1,000 GitHub stars</li>
          <li>50,000 monthly downloads on npm, PyPI, crates.io or a similar registry</li>
          <li>10 outside contributors with merged pull requests in the last 12 months</li>
          <li>A listed maintainer role on a foundation or language project</li>
        </ul>
        <a
          href="mailto:hello@rustanything.ai?subject=Rust%20Anything%20Pro%20for%20open%20source"
          className={`${link} text-sm`}
        >
          Apply with your repository link
        </a>
      </div>
    </section>
  )
}
