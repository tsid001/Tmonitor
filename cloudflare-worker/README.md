# Tmonitor Feedback Relay (Cloudflare Worker)

Allows users to send **anonymous, zero-account** bug reports and feedback directly from inside Tmonitor. Reports are rate-limited (5/hour per hashed IP — raw IPs are never stored) and appear directly in your GitHub Issues inbox.

## 3-Minute Setup

1. **Create a GitHub Token**
   - Go to **GitHub → Settings → Developer settings → Personal access tokens → Fine-grained tokens → Generate new token**.
   - **Repository access:** Only select repositories → `tsid001/Tmonitor`.
   - **Permissions → Repository permissions → Issues:** `Read and write`.
   - Copy the token.

2. **Deploy the Worker**
   - Go to [dash.cloudflare.com](https://dash.cloudflare.com/) → **Workers & Pages → Create → Create Worker**.
   - Name it `tmonitor-feedback` → **Deploy**.
   - Click **Edit code**, paste the contents of [`worker.js`](./worker.js), and click **Deploy**.

3. **Add Your Secret**
   - In the Worker, open **Settings → Variables and Secrets → Add**.
   - Type: **Secret** · Name: `GITHUB_TOKEN` · Value: paste your GitHub token → **Deploy**.

4. **Connect Tmonitor**
   - Copy your Worker URL (e.g., `https://tmonitor-feedback.<your-subdomain>.workers.dev`).
   - Update `FEEDBACK_ENDPOINT` in [`src/feedback.rs`](../src/feedback.rs) and rebuild with `cargo build --release`.

*(Optional CLI deploy: `npx wrangler secret put GITHUB_TOKEN` then `npx wrangler deploy`.)*
