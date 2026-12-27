# Join recordings through Google Drive

Record on your laptop and on your phone, and get one bundle with both. Lookhere keeps recordings in a **Lookhere** folder in your own Google Drive. There is no Lookhere account or server.

**Status: not yet tried with a real Google account.** It is tested against a stand-in built from Google's documentation. For now you also need your own [Google credentials](#google-credentials-for-developers).

## Connect

```bash
lookhere drive connect
```

Your browser opens so you can sign in. After that, `lookhere make` also saves to Drive. Use `lookhere make --local` to keep one recording on this computer.

Lookhere sees only files it makes and videos you pick, not the rest of your Drive. The files are not encrypted by Lookhere, so Google stores them and could technically read them.

## Add a recording from your phone

1. Record the screen with your phone's own recorder.
2. Share the video to Google Drive.
3. On your computer, run `lookhere drive add` and pick the video in the browser.

You get one bundle with the phone's recording and everything recorded within 30 minutes of it. The video itself stays in your Drive, with nothing hidden in it, so delete it there if you no longer need it. While Lookhere reads the video, a copy is in this computer's temporary folder. It is deleted afterwards, unless the program is stopped by force.

## Look around and rearrange

| Command | What it does |
|---|---|
| `lookhere drive list` | Lists the stories in Drive and the ID of each recording |
| `lookhere drive get` | Writes the latest story as one bundle. Add a recording's ID or a title for another one |
| `lookhere drive save checkout-problem` | Saves a bundle made earlier |
| `lookhere drive move k3f9 --to a2b3` | Moves a recording into the story that holds `a2b3` |
| `lookhere drive move k3f9 --new "Refunds"` | Gives a recording a story of its own |
| `lookhere drive disconnect` | Stops using Drive on this computer |

You can also rename, move and delete the folders in Drive itself.

## Google credentials, for developers

Google has to know which app is asking. Credentials are not in this repository. Release builds will have them built in. To make your own, which is free:

1. [Create a project](https://console.cloud.google.com/projectcreate) called `Lookhere`.
2. Turn on the [Google Drive API](https://console.cloud.google.com/apis/library/drive.googleapis.com) and the [Google Picker API](https://console.cloud.google.com/apis/library/picker.googleapis.com) in it.
3. Open [Branding](https://console.cloud.google.com/auth/branding) and choose **Get started**. Name the app `Lookhere`, choose **External**, and enter your email address where it asks for one.
4. Under [Audience](https://console.cloud.google.com/auth/audience), add your own address as a test user.
5. Under [Data Access](https://console.cloud.google.com/auth/scopes), add the scope `https://www.googleapis.com/auth/drive.file`.
6. Under [Clients](https://console.cloud.google.com/auth/clients), create a client of type **Desktop app**. Copy its ID and secret.

Then build them in:

```bash
LOOKHERE_GOOGLE_CLIENT_ID="..." LOOKHERE_GOOGLE_CLIENT_SECRET="..." cargo install --path crates/lookhere
```

Setting the same two variables when running `lookhere` works too. While the project is in testing mode, Google asks you to connect again every 7 days.
