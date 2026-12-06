# First run

The first launch opens one skippable screen in three steps. You can finish it later; nothing is
blocked until you choose a server.

<p align="center">
  <img src="images/welcome-one.png" width="48%" alt="First run, step 1">
  <img src="images/welcome-two.png" width="48%" alt="First run, step 2">
</p>

## Step 1: what it does

DayShift Resolver blocks every Steam relay except the server you pick. The block ends when the PC
restarts, not when the window closes. The screen also has the update switch. Leave it on to check
for a newer version once at launch; nothing downloads until you choose to install it.

Choose **Next**.

## Step 2: match detection (optional)

The game's log lets a pick made during a match wait for the match to end. Blocking works without
it, but a mid-match pick then applies at once.

If you want it:

1. In Steam, open your Library.
2. Right-click Deadlock and choose **Properties**.
3. Under **Launch Options**, add `-condebug -lognetapi`.
4. Choose **Copy launch options** on this screen if you want the text on the clipboard.
5. Start the game, then choose **Check again**.

The app never edits the game's files or launch options. If Steam isn't found, blocking still works.
Choose **Next**.

## Step 3: pick a server

Type to search by city, code or region, then choose the server you want the game to use. You can
change it later on Home.

<p align="center">
  <img src="images/welcome-three.png" width="58%" alt="First run, step 3">
</p>

Choose **Finish**. The setup is marked done, and Home opens with your block on.

## Skipping

Choose **Skip setup** at the top right at any time. You can still pick a server on Home and set up
match detection later from [Help](The-Window) or by adding the launch options yourself.

## Next

- [Using DayShift Resolver](Using-DayShift-Resolver)
- [Testing your setup](Testing-Your-Setup)
- [The window](The-Window)
