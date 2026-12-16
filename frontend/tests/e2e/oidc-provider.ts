/**
 * A stand-in for Google's OpenID Connect provider, for the end-to-end tests. The
 * server under test is pointed at it with its test-only overrides (see
 * playwright.config.ts), so the browser makes the real round trip: Iceplot → here →
 * back to Iceplot's callback, and Iceplot exchanges the code and checks the ID token
 * exactly as it would with Google.
 *
 * - `GET /authorize` skips the account chooser and redirects straight back with a
 *   code. It signs in whoever the `e2e_google` cookie (on this host) names, as JSON
 *   `{ sub, email, name }`; the value `deny` plays someone pressing Cancel.
 * - `POST /token` checks the client secret, redirect URI and PKCE verifier, then
 *   returns an RS256 ID token carrying the nonce from the authorization request.
 * - `GET /jwks` publishes the signing key.
 *
 * Run with `node tests/e2e/oidc-provider.ts`; `OIDC_PORT` picks the port.
 */
import { createHash, generateKeyPairSync, randomBytes, sign } from 'node:crypto';
import { createServer, type IncomingMessage, type ServerResponse } from 'node:http';

const IDENTITY_COOKIE = 'e2e_google';

const port = Number(process.env.OIDC_PORT ?? 4179);
const issuer = process.env.OIDC_ISSUER ?? `http://localhost:${String(port)}`;
const clientSecret = process.env.OIDC_CLIENT_SECRET ?? 'e2e-client-secret';

const { privateKey, publicKey } = generateKeyPairSync('rsa', { modulusLength: 2048 });
const kid = `e2e-${randomBytes(4).toString('hex')}`;
const jwk = { ...publicKey.export({ format: 'jwk' }), kid, alg: 'RS256', use: 'sig' };

interface Identity {
  sub: string;
  email: string;
  name: string;
}

interface Grant {
  identity: Identity;
  clientId: string;
  redirectUri: string;
  nonce: string;
  codeChallenge: string;
}

/** Codes waiting to be exchanged. Each can be used once. */
const grants = new Map<string, Grant>();

const base64url = (data: Buffer | string) => Buffer.from(data).toString('base64url');

function idToken(grant: Grant): string {
  const now = Math.floor(Date.now() / 1000);
  const header = base64url(JSON.stringify({ alg: 'RS256', typ: 'JWT', kid }));
  const claims = base64url(
    JSON.stringify({
      iss: issuer,
      azp: grant.clientId,
      aud: grant.clientId,
      sub: grant.identity.sub,
      email: grant.identity.email,
      email_verified: true,
      name: grant.identity.name,
      nonce: grant.nonce,
      iat: now,
      exp: now + 3600,
    }),
  );
  const signature = sign('RSA-SHA256', Buffer.from(`${header}.${claims}`), privateKey);
  return `${header}.${claims}.${base64url(signature)}`;
}

function cookie(request: IncomingMessage, name: string): string | undefined {
  for (const pair of (request.headers.cookie ?? '').split(';')) {
    const [key, ...value] = pair.trim().split('=');
    if (key === name) return decodeURIComponent(value.join('='));
  }
  return undefined;
}

const DEFAULT_IDENTITY: Identity = {
  sub: 'e2e-default',
  email: 'fan@example.com',
  name: 'Ice Fan',
};

function json(response: ServerResponse, status: number, body: unknown) {
  response.writeHead(status, { 'content-type': 'application/json', 'cache-control': 'no-store' });
  response.end(JSON.stringify(body));
}

function authorize(url: URL, request: IncomingMessage, response: ServerResponse) {
  const param = (name: string) => url.searchParams.get(name) ?? '';
  const redirectUri = param('redirect_uri');
  const valid =
    param('response_type') === 'code' &&
    param('code_challenge_method') === 'S256' &&
    param('scope').split(' ').includes('openid') &&
    param('client_id') !== '' &&
    param('nonce') !== '' &&
    param('code_challenge') !== '' &&
    redirectUri.startsWith('http');
  if (!valid) {
    json(response, 400, { error: 'invalid_request' });
    return;
  }
  const back = new URL(redirectUri);
  back.searchParams.set('state', param('state'));
  const who = cookie(request, IDENTITY_COOKIE);
  if (who === 'deny') {
    back.searchParams.set('error', 'access_denied');
  } else {
    const code = randomBytes(16).toString('hex');
    grants.set(code, {
      identity: who ? (JSON.parse(who) as Identity) : DEFAULT_IDENTITY,
      clientId: param('client_id'),
      redirectUri,
      nonce: param('nonce'),
      codeChallenge: param('code_challenge'),
    });
    back.searchParams.set('code', code);
  }
  response.writeHead(302, { location: back.toString() });
  response.end();
}

async function token(request: IncomingMessage, response: ServerResponse) {
  let body = '';
  for await (const chunk of request) body += String(chunk);
  const form = new URLSearchParams(body);
  const code = form.get('code') ?? '';
  const grant = grants.get(code);
  grants.delete(code);
  const verifier = form.get('code_verifier') ?? '';
  const proper =
    grant !== undefined &&
    form.get('grant_type') === 'authorization_code' &&
    form.get('client_id') === grant.clientId &&
    form.get('client_secret') === clientSecret &&
    form.get('redirect_uri') === grant.redirectUri &&
    createHash('sha256').update(verifier).digest('base64url') === grant.codeChallenge;
  if (!proper) {
    json(response, 400, { error: 'invalid_grant' });
    return;
  }
  json(response, 200, {
    access_token: randomBytes(16).toString('hex'),
    token_type: 'Bearer',
    expires_in: 3599,
    scope: 'openid email profile',
    id_token: idToken(grant),
  });
}

const server = createServer((request, response) => {
  const url = new URL(request.url ?? '/', issuer);
  if (request.method === 'GET' && url.pathname === '/health') json(response, 200, { ok: true });
  else if (request.method === 'GET' && url.pathname === '/authorize')
    authorize(url, request, response);
  else if (request.method === 'POST' && url.pathname === '/token')
    token(request, response).catch(() => {
      json(response, 500, { error: 'server_error' });
    });
  else if (request.method === 'GET' && url.pathname === '/jwks')
    json(response, 200, { keys: [jwk] });
  else json(response, 404, { error: 'not_found' });
});

// No host: listen on every address, so both `localhost` (which the browser may
// resolve to ::1) and 127.0.0.1 reach it.
server.listen(port, () => {
  console.log(`Fake Google listening on ${issuer}`);
});
