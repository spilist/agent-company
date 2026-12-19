import * as fs from "node:fs";
import * as path from "node:path";
import { getAgentDir, type ExtensionAPI } from "@earendil-works/pi-coding-agent";

const PROVIDER = "opengateway";
const MODEL = "deepseek/deepseek-v4.1-flash-eco";

function limit(): number {
	const parsed = Number.parseInt(process.env.AC_WORKER_CONCURRENCY_PI ?? "1", 10);
	return Number.isSafeInteger(parsed) && parsed > 0 ? parsed : 1;
}

function alive(pid: number): boolean {
	if (!Number.isSafeInteger(pid) || pid <= 0) return false;
	try {
		process.kill(pid, 0);
		return true;
	} catch (error) {
		return (error as NodeJS.ErrnoException).code === "EPERM";
	}
}

function retryAfter(headers: Record<string, string>, now = Date.now()): number {
	const entry = Object.entries(headers).find(([name]) => name.toLowerCase() === "retry-after");
	if (!entry) return 0;
	const seconds = Number(entry[1]);
	if (Number.isFinite(seconds) && seconds >= 0) return now + seconds * 1000;
	const date = Date.parse(entry[1]);
	return Number.isFinite(date) && date > now ? date : 0;
}

export default function (pi: ExtensionAPI) {
	if (process.env.AC_WORKER_PI !== "1") return;
	const directory = path.join(getAgentDir(), ".ac-pi-leases");
	const cooldown = path.join(directory, "cooldown.json");
	let held: string | null = null;

	const sleep = (milliseconds: number) => new Promise<void>((resolve) => setTimeout(resolve, milliseconds));
	const release = () => {
		if (!held) return;
		try {
			const record = JSON.parse(fs.readFileSync(held, "utf8"));
			if (record.pid === process.pid) fs.unlinkSync(held);
		} catch {}
		held = null;
	};
	const acquire = async () => {
		if (held) return;
		fs.mkdirSync(directory, { recursive: true });
		for (;;) {
			try {
				const until = JSON.parse(fs.readFileSync(cooldown, "utf8")).until;
				if (typeof until === "number" && until > Date.now()) {
					await sleep(Math.min(until - Date.now(), 1000));
					continue;
				}
			} catch {}
			for (let slot = 0; slot < limit(); slot++) {
				const file = path.join(directory, `slot-${slot}.json`);
				try {
					const fd = fs.openSync(file, "wx", 0o600);
					fs.writeFileSync(fd, JSON.stringify({ pid: process.pid, provider: PROVIDER, model: MODEL }));
					fs.closeSync(fd);
					held = file;
					return;
				} catch (error) {
					if ((error as NodeJS.ErrnoException).code !== "EEXIST") throw error;
					try {
						const record = JSON.parse(fs.readFileSync(file, "utf8"));
						if (!alive(record.pid)) fs.unlinkSync(file);
					} catch {}
				}
			}
			await sleep(50 + Math.floor(Math.random() * 75));
		}
	};

	pi.on("before_provider_request", async (_event, ctx) => {
		if (ctx.model.provider !== PROVIDER || ctx.model.id !== MODEL) {
			throw new Error(`Pi worker is pinned to ${PROVIDER}/${MODEL}`);
		}
		await acquire();
		return undefined;
	});
	pi.on("after_provider_response", (event) => {
		if (event.status !== 429) return;
		const until = retryAfter(event.headers);
		if (!until) return;
		fs.mkdirSync(directory, { recursive: true });
		const temp = `${cooldown}.${process.pid}.tmp`;
		fs.writeFileSync(temp, JSON.stringify({ until }));
		fs.renameSync(temp, cooldown);
	});
	pi.on("message_end", (event) => {
		if (event.message.role === "assistant") release();
	});
	pi.on("agent_end", release);
	pi.on("session_shutdown", release);
}
