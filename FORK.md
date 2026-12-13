# KeyPeek fork · Bluetooth startup

The [official desktop builds](https://github.com/srwi/keypeek/releases) come from [srwi/keypeek](https://github.com/srwi/keypeek). This fork is for development. It does not install updates on anyone's computer.

## Where to look

| Branch | Role |
| --- | --- |
| [srwi/master](https://github.com/srwi/keypeek/tree/master) | Upstream, the original author's source. |
| [edsattar/master](https://github.com/edsattar/keypeek/tree/master) | The same app plus this guide and our own sync workflow. A few commits ahead is normal. |
| [feat/auto-connect](https://github.com/edsattar/keypeek/tree/feat/auto-connect) | The experiment, based directly on upstream so a contribution can omit the fork maintenance files. |

The experiment covers a keyboard that is off at sign-in and comes online later. Keep reconnection optional, wait without grabbing focus and respect a deliberate Disconnect. Use a locally saved layout for a read-only overlay. A normal unlocked connection remains necessary for editing or refreshing the layout. See [discussion #25](https://github.com/srwi/keypeek/issues/25), [dan-dr's work](https://github.com/dan-dr/keypeek/tree/feat/auto-connect-settings) and [the original author's prototype](https://github.com/srwi/keypeek/tree/auto-connect).

## Daily updates

[Sync and test KeyPeek](https://github.com/edsattar/keypeek/actions/workflows/upstream-sync.yml) checks the official master at 18:23 UTC each day. A scheduled run skips Windows builds if both branches are current. To test both on demand, use **Run workflow** on **master**. This can also merge pending updates after the checks pass.

1. Git computes proposed merges in temporary storage. Conflicts, incoming workflow changes or missing branches stop the run.
2. Standard Windows runners test the affected desktop and library code and build the Windows app. The test jobs have read-only repository access.
3. A separate job rechecks the upstream and fork revisions and pushes the tested trees together. It cannot force-push. It does not run candidate code, create a release, install software or send a pull request.

A red run means open the failed step and investigate before merging. Check workflow edits by hand. If someone just pushed new code, run against the latest tips instead. GitHub can [pause schedules after 60 days of repository inactivity](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/disable-and-enable-workflows). Re-enable the workflow in Actions if needed.

## Contributing

Before proposing changes, coordinate on the existing discussion. Follow the [contributor guide](CONTRIBUTING.md), keep each proposal focused and include the tests performed. Compare the feature branch directly with the original project's master. A passing automated check still needs a real Bluetooth test, including sign-in with the keyboard off, late power-on, reconnect after sleep and a manual disconnect.
