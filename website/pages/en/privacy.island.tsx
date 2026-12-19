import Navbar from '../../components/site/Navbar' with { island: 'load' }
import LegalPage, { DataUse } from '../../components/site/LegalPage'
import { messages } from '../../lib/i18n'
import { localizedNav } from '../../lib/nav'

export default function Privacy() {
  return (
    <LegalPage
      navbar={<Navbar currentPath="/privacy" locale="en" ui={messages('en').ui} nav={localizedNav('en')} />}
    >
      <h1>Privacy and cookies</h1>
      <p>Last updated: 19 December 2026. <a href="/kvkk" lang="tr">Türkçe KVKK aydınlatma metni</a></p>
      <p>
        Rust Anything is run by Erkam Yaman in Istanbul, Türkiye, who decides how the data below is used. Write to{' '}
        <a href="mailto:hello@rustanything.ai">hello@rustanything.ai</a> about anything on this page.
      </p>

      <h2>Cookies and browser storage</h2>
      <p>
        This website sets no cookies. If you change the color theme or language, your browser saves that choice in
        local storage under <code>theme</code> and <code>locale</code>. It stays on your device and you can clear it in
        your browser settings. Polar's checkout and customer portal are separate websites with their own cookies.
      </p>

      <h2>What we collect and why</h2>
      <DataUse
        title="You visit the website"
        rows={[
          ['Data', "IP address and browser details in each request; page views and load times through Cloudflare Web Analytics"],
          ['Why', "To deliver and protect the website and see which pages work"],
          ['How long', "Cloudflare's retention period"],
        ]}
      />
      <DataUse
        title="You join the skill seller waitlist"
        rows={[
          ['Data', "Email address, optional note, signup time"],
          ['Why', "To contact you about that waitlist"],
          ['How long', "Until you ask us to delete it or the waitlist closes"],
        ]}
      />
      <DataUse
        title="You buy Pro"
        rows={[
          ['Data', "Name, email, billing address and order details, collected by Polar and visible to us there"],
          ['Why', "To provide your subscription, support and refunds"],
          ['How long', "While you subscribe, then as long as tax and accounting law requires"],
        ]}
      />
      <DataUse
        title="You use the Pro server"
        rows={[
          ['Data', "License key and the requests your agent sends. Our log keeps a shortened license ID, the tool name and whether the call failed. It leaves out your key, search terms and code"],
          ['Why', "To check your license, answer the request and fix faults"],
          ['How long', "Cloudflare deletes these logs within 7 days"],
        ]}
      />
      <DataUse
        title="You email us"
        rows={[
          ['Data', "Your address and message"],
          ['Why', "To reply"],
          ['How long', "Until the conversation no longer needs it, or you ask us to delete it"],
        ]}
      />
      <p>
        The free CLI needs no account and sends us nothing. We do not see card numbers, sell personal data or show ads.
      </p>

      <h2>Legal reasons</h2>
      <p>
        We use purchase, license and support data to carry out our contract with you. We use website and server logs
        for our legitimate interest in running a safe, working service. We use waitlist data because you asked us to
        contact you.
      </p>

      <h2>Who receives data</h2>
      <ul>
        <li><a href="https://www.cloudflare.com/privacypolicy/">Cloudflare</a> hosts the website, the Pro server and the waitlist, and measures page views.</li>
        <li><a href="https://polar.sh/legal/privacy">Polar</a> sells the subscription, takes payment and checks license keys.</li>
        <li><a href="https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement">GitHub</a> serves profile pictures on our pages, so it receives your IP address and browser details.</li>
        <li>Our email providers carry messages you send us and messages we send you.</li>
      </ul>
      <p>These companies may process data outside your country, including in the United States.</p>

      <h2>Your rights</h2>
      <p>
        You can ask for a copy of your data, a correction or its deletion, object to how we use it, or leave a waitlist.
        Email <a href="mailto:hello@rustanything.ai">hello@rustanything.ai</a> and we will answer within 30 days. You can
        also complain to your local data protection authority. In Türkiye that is the{' '}
        <a href="https://www.kvkk.gov.tr">Personal Data Protection Authority</a>.
      </p>

      <h2>Changes</h2>
      <p>We update the date above when this page changes.</p>
    </LegalPage>
  )
}
