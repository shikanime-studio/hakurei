//! The client's link to the other players: its own name, what is said, the group,
//! the friends, the guild and trades. It runs from sign-in until the app closes.

use std::cell::RefCell;
use std::time::Duration;

use hakurei_client::world::contest_service_client::ContestServiceClient;
use hakurei_client::world::errand_service_client::ErrandServiceClient;
use hakurei_client::world::incident_service_client::IncidentServiceClient;
use hakurei_client::world::lobby_service_client::LobbyServiceClient;
use hakurei_client::world::news_service_client::NewsServiceClient;
use hakurei_client::world::rank_service_client::RankServiceClient;
use hakurei_client::world::social_service_client::SocialServiceClient;
use hakurei_client::world::trade_service_client::TradeServiceClient;
use hakurei_client::world::{
    AcceptFriendRequest, AgreeTradeRequest, AnswerGuildRequest, AnswerInvitationRequest,
    AnswerTradeRequest, AskFriendRequest, AskTradeRequest, Bag, BlockPlayerRequest, BuyLotRequest,
    CancelTradeRequest, Contests, CraftRequest, DeclineSparRequest, DoErrandRequest, DonateRequest,
    Errands, FeastRequest, FoundGuildRequest, Friends, GetBagRequest, GetContestsRequest,
    GetErrandsRequest, GetFriendsRequest, GetGroupRequest, GetGuildRequest, GetIncidentRequest,
    GetMarketRequest, GetNewspaperRequest, GetProfileRequest, GetRankingRequest, GetTradeRequest,
    Group, GuildRank, GuildView, IncidentView, InviteRequest, InviteToGuildRequest,
    LeaveGroupRequest, LeaveGuildRequest, ListenRequest, MarketView, Newspaper, OfferTradeRequest,
    Player, Ranking, RemoveFriendRequest, RemoveFromGuildRequest, RenameRequest,
    ReportPlayerRequest, SayRequest, SellLotRequest, SetGuildRankRequest, SocialEvent, Stack,
    SupportRequest, TakeLotBackRequest, TradeView, UnblockPlayerRequest, say_request,
    social_event::Event,
};
use tokio::sync::mpsc;
use tokio::time::MissedTickBehavior;

use crate::net::{TokenSlot, auth_interceptor};

/// Pause before listening again after the stream ended.
const RETRY_AFTER: Duration = Duration::from_secs(2);
/// How often to ask where the others of the group are, and which invitations
/// are still open. Nothing tells the client about either.
const GROUP_EVERY: Duration = Duration::from_secs(3);
/// How often to ask which friends and members of the guild are in the
/// game.
const FRIENDS_EVERY: Duration = Duration::from_secs(15);
/// How often to ask how the contests stand, and the incident.
const WORLD_EVERY: Duration = Duration::from_secs(120);

#[derive(Clone)]
pub enum SocialCommand {
    Say {
        text: String,
        to: say_request::To,
    },
    Rename(String),
    Invite(String),
    /// Whose invitation, by number, and whether to join them.
    Answer(u64, bool),
    LeaveGroup,
    /// By name. Agrees if they asked first.
    AskFriend(String),
    /// By number.
    AcceptFriend(u64),
    RemoveFriend(u64),
    Block(u64),
    Unblock(u64),
    /// With the name of the player it is about.
    Report(String, ReportPlayerRequest),
    /// By name.
    FoundGuild(String),
    InviteToGuild(String),
    /// Which guild, by id, and whether to join it.
    AnswerGuild(u64, bool),
    LeaveGuild,
    /// By number.
    RemoveFromGuild(u64),
    SetGuildRank(u64, GuildRank),
    /// Look again at what the player carries.
    ReadBag,
    ReadMarket,
    /// An issue, or the latest with 0.
    ReadNewspaper(u32),
    /// Offerings for the shrine.
    Donate(u32),
    ReadContests,
    ReadRanking,
    ReadIncident,
    /// Join the feast after the incident.
    Feast,
    /// Do what the player can do here for an errand, by id.
    DoErrand(&'static str),
    /// A side, by id, or none with an empty text.
    Support(String),
    /// Say no in this battle, which waits for the player.
    DeclineSpar(u64),
    /// With the price for all of them.
    SellLot(Stack, u32),
    BuyLot(u64),
    TakeLotBack(u64),
    /// Make an item, by id.
    Craft(String),
    /// By name.
    AskTrade(String),
    /// Whose question, by number, and whether to trade.
    AnswerTrade(u64, bool),
    OfferTrade(Vec<Stack>),
    /// To this revision.
    AgreeTrade(u64),
    CancelTrade,
}

pub enum SocialUpdate {
    /// The player's own number and name, each time they start to listen.
    Me(Player),
    Renamed(Player),
    Event(SocialEvent),
    /// The player's group and invitations, whenever they may have changed.
    Group(Group),
    /// The player's friends, whenever they may have changed.
    Friends(Friends),
    /// The player asked somebody to be friends, or agreed.
    AskedFriend(String, Friends),
    /// The player's guild and invitations, whenever they may have changed.
    Guild(GuildView),
    /// The server has passed on an invitation to the guild.
    InvitedToGuild(String),
    /// What the player carries, whenever it may have changed.
    Bag(Bag),
    Market(MarketView),
    Newspaper(Newspaper),
    /// The sides and their faith, whenever it may have changed.
    Contests(Contests),
    /// Who is how good at ranked duels, whenever it may have changed.
    Ranking(Ranking),
    /// What happens to all of Gensokyo, whenever it may have changed.
    Incident(IncidentView),
    /// The errands of today, whenever they may have changed.
    Errands(Errands),
    /// The player was at the feast.
    Feasted(IncidentView),
    /// The shrine has the offerings. With all that the player gave this week.
    Donated(u64),
    /// The market has taken what the player wants to sell.
    Listed,
    /// The player's trade and who asks for one, whenever they may have changed.
    Trade(TradeView),
    /// The answer to one `OfferTrade`: the trade with it, or why not.
    Offered(TradeView),
    OfferRefused(String),
    /// The server has kept a report about this player.
    Reported(String),
    /// The server has passed on a question to trade.
    AskedTrade(String),
    /// The server has passed on an invitation to this player.
    Invited(String),
    /// The server did not do what the player asked for.
    Refused(String),
    /// Events are missed until the next `Me`.
    Silent,
}

pub fn spawn(
    addr: String,
    token: TokenSlot,
    mut commands: mpsc::UnboundedReceiver<SocialCommand>,
    updates: mpsc::UnboundedSender<SocialUpdate>,
) {
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("social runtime");
        runtime.block_on(async move {
            // Connects with the first request, and again after losing the server.
            let endpoint = match hakurei_client::endpoint(&addr) {
                Ok(endpoint) => endpoint,
                Err(e) => {
                    eprintln!("social: bad address: {e}");
                    return;
                }
            };
            // Replaced after a failure: this server may be cut off while others work.
            let channel = RefCell::new(endpoint.connect_lazy());
            let trader = || {
                let interceptor = auth_interceptor(token.clone());
                TradeServiceClient::with_interceptor(channel.borrow().clone(), interceptor)
            };
            let reporter = || {
                let interceptor = auth_interceptor(token.clone());
                NewsServiceClient::with_interceptor(channel.borrow().clone(), interceptor)
            };
            let referee = || {
                let interceptor = auth_interceptor(token.clone());
                ContestServiceClient::with_interceptor(channel.borrow().clone(), interceptor)
            };
            let witness = || {
                let interceptor = auth_interceptor(token.clone());
                IncidentServiceClient::with_interceptor(channel.borrow().clone(), interceptor)
            };
            let judge = || {
                let interceptor = auth_interceptor(token.clone());
                RankServiceClient::with_interceptor(channel.borrow().clone(), interceptor)
            };
            let neighbour = || {
                let interceptor = auth_interceptor(token.clone());
                ErrandServiceClient::with_interceptor(channel.borrow().clone(), interceptor)
            };
            let lobby = || {
                let interceptor = auth_interceptor(token.clone());
                LobbyServiceClient::with_interceptor(channel.borrow().clone(), interceptor)
            };
            let client = || {
                let interceptor = auth_interceptor(token.clone());
                SocialServiceClient::with_interceptor(channel.borrow().clone(), interceptor)
            };
            let listening = async {
                let mut heard = false;
                loop {
                    let mut client = client();
                    let mut trader = trader();
                    let mut listen = async || {
                        // Listen first, so that nothing falls between the two.
                        let events = client.listen(ListenRequest {}).await?.into_inner();
                        let me = client.get_profile(GetProfileRequest {}).await?.into_inner();
                        let group = client.get_group(GetGroupRequest {}).await?.into_inner();
                        let friends = client.get_friends(GetFriendsRequest {}).await?;
                        let friends = friends.into_inner();
                        let guild = client.get_guild(GetGuildRequest {}).await?.into_inner();
                        let bag = trader.get_bag(GetBagRequest {}).await?.into_inner();
                        let trade = trader.get_trade(GetTradeRequest {}).await?.into_inner();
                        Ok::<_, tonic::Status>((events, me, group, friends, guild, bag, trade))
                    };
                    match listen().await {
                        Ok((mut events, me, group, friends, guild, bag, trade)) => {
                            heard = true;
                            let _ = updates.send(SocialUpdate::Me(me));
                            let mut watched = is_anybody(&group);
                            let _ = updates.send(SocialUpdate::Group(group));
                            let mut befriended = !friends.friends.is_empty();
                            let _ = updates.send(SocialUpdate::Friends(friends));
                            let mut enlisted = !guild.members.is_empty();
                            let _ = updates.send(SocialUpdate::Guild(guild));
                            let _ = updates.send(SocialUpdate::Bag(bag));
                            let mut dealing = is_dealing(&trade);
                            let _ = updates.send(SocialUpdate::Trade(trade));
                            // Refused while there is no newspaper.
                            let latest = GetNewspaperRequest { issue: 0 };
                            if let Ok(paper) = reporter().get_newspaper(latest).await {
                                let _ = updates.send(SocialUpdate::Newspaper(paper.into_inner()));
                            }
                            let mut greet = tokio::time::interval(FRIENDS_EVERY);
                            greet.set_missed_tick_behavior(MissedTickBehavior::Delay);
                            let mut count = tokio::time::interval(WORLD_EVERY);
                            count.set_missed_tick_behavior(MissedTickBehavior::Delay);
                            let mut look = tokio::time::interval(GROUP_EVERY);
                            look.set_missed_tick_behavior(MissedTickBehavior::Delay);
                            loop {
                                // What to read again.
                                let (mut of_group, mut of_friends, mut of_guild) =
                                    (false, false, false);
                                let (mut of_bag, mut of_trade) = (false, false);
                                tokio::select! {
                                    event = events.message() => match event {
                                        Ok(Some(event)) => match event.event {
                                            Some(Event::GroupChanged(_)) => of_group = true,
                                            Some(Event::FriendsChanged(_)) => of_friends = true,
                                            Some(Event::GuildChanged(_)) => of_guild = true,
                                            Some(Event::BagChanged(_)) => of_bag = true,
                                            Some(Event::TradeChanged(_)) => of_trade = true,
                                            _ => {
                                                let _ = updates.send(SocialUpdate::Event(event));
                                            }
                                        },
                                        _ => break,
                                    },
                                    _ = look.tick(), if watched || dealing => {
                                        (of_group, of_trade) = (watched, dealing);
                                    }
                                    _ = count.tick() => {
                                        // Refused while there are no contests.
                                        let request = GetContestsRequest {};
                                        if let Ok(all) = referee().get_contests(request).await {
                                            let all = all.into_inner();
                                            let _ = updates.send(SocialUpdate::Contests(all));
                                        }
                                        let request = GetIncidentRequest {};
                                        if let Ok(view) = witness().get_incident(request).await {
                                            let view = view.into_inner();
                                            let _ = updates.send(SocialUpdate::Incident(view));
                                        }
                                        let request = GetRankingRequest {};
                                        if let Ok(all) = judge().get_ranking(request).await {
                                            let all = all.into_inner();
                                            let _ = updates.send(SocialUpdate::Ranking(all));
                                        }
                                        let request = GetErrandsRequest {};
                                        if let Ok(all) = neighbour().get_errands(request).await {
                                            let all = all.into_inner();
                                            let _ = updates.send(SocialUpdate::Errands(all));
                                        }
                                    }
                                    _ = greet.tick(), if befriended || enlisted => {
                                        (of_friends, of_guild) = (befriended, enlisted);
                                    }
                                }
                                // After a failure, try again with the next tick.
                                let failed = |e: tonic::Status| {
                                    eprintln!("social: {}", e.message());
                                    true
                                };
                                if of_group {
                                    watched = match client.get_group(GetGroupRequest {}).await {
                                        Ok(group) => {
                                            let group = group.into_inner();
                                            let watched = is_anybody(&group);
                                            let _ = updates.send(SocialUpdate::Group(group));
                                            watched
                                        }
                                        Err(e) => failed(e),
                                    };
                                }
                                if of_friends {
                                    befriended =
                                        match client.get_friends(GetFriendsRequest {}).await {
                                            Ok(friends) => {
                                                let friends = friends.into_inner();
                                                let befriended = !friends.friends.is_empty();
                                                let _ =
                                                    updates.send(SocialUpdate::Friends(friends));
                                                befriended
                                            }
                                            Err(e) => failed(e),
                                        };
                                }
                                if of_bag {
                                    match trader.get_bag(GetBagRequest {}).await {
                                        Ok(bag) => {
                                            let _ =
                                                updates.send(SocialUpdate::Bag(bag.into_inner()));
                                        }
                                        Err(e) => {
                                            failed(e);
                                        }
                                    }
                                }
                                if of_trade {
                                    dealing = match trader.get_trade(GetTradeRequest {}).await {
                                        Ok(trade) => {
                                            let trade = trade.into_inner();
                                            let dealing = is_dealing(&trade);
                                            let _ = updates.send(SocialUpdate::Trade(trade));
                                            dealing
                                        }
                                        Err(e) => failed(e),
                                    };
                                }
                                if of_guild {
                                    enlisted = match client.get_guild(GetGuildRequest {}).await {
                                        Ok(guild) => {
                                            let guild = guild.into_inner();
                                            let enlisted = !guild.members.is_empty();
                                            let _ = updates.send(SocialUpdate::Guild(guild));
                                            enlisted
                                        }
                                        Err(e) => failed(e),
                                    };
                                }
                            }
                        }
                        Err(e) => eprintln!("social: {}", e.message()),
                    }
                    if std::mem::take(&mut heard) {
                        let _ = updates.send(SocialUpdate::Silent);
                    }
                    tokio::time::sleep(RETRY_AFTER).await;
                    channel.replace(endpoint.connect_lazy());
                }
            };
            let speaking = async {
                while let Some(command) = commands.recv().await {
                    let mut client = client();
                    let mut trader = trader();
                    let deals = matches!(
                        command,
                        SocialCommand::SellLot(..)
                            | SocialCommand::BuyLot(_)
                            | SocialCommand::TakeLotBack(_)
                            | SocialCommand::Donate(_)
                            | SocialCommand::Feast
                            | SocialCommand::DoErrand(_)
                    );
                    let answer = match command {
                        SocialCommand::Say { text, to } => {
                            let request = SayRequest { text, to: Some(to) };
                            client.say(request).await.map(|_| None)
                        }
                        SocialCommand::Rename(name) => {
                            let renamed = client.rename(RenameRequest { name }).await;
                            renamed.map(|me| Some(SocialUpdate::Renamed(me.into_inner())))
                        }
                        SocialCommand::Invite(name) => {
                            let request = InviteRequest { name: name.clone() };
                            let invited = client.invite(request).await;
                            invited.map(|_| Some(SocialUpdate::Invited(name)))
                        }
                        SocialCommand::Answer(from, accept) => {
                            let answer = AnswerInvitationRequest { from, accept };
                            let group = client.answer_invitation(answer).await;
                            group.map(|group| Some(SocialUpdate::Group(group.into_inner())))
                        }
                        SocialCommand::AskFriend(name) => {
                            let request = AskFriendRequest { name: name.clone() };
                            let asked = client.ask_friend(request).await;
                            asked.map(|r| Some(SocialUpdate::AskedFriend(name, r.into_inner())))
                        }
                        SocialCommand::AcceptFriend(number) => {
                            let friends = client.accept_friend(AcceptFriendRequest { number });
                            let friends = friends.await;
                            friends.map(|r| Some(SocialUpdate::Friends(r.into_inner())))
                        }
                        SocialCommand::RemoveFriend(number) => {
                            let friends = client.remove_friend(RemoveFriendRequest { number });
                            let friends = friends.await;
                            friends.map(|r| Some(SocialUpdate::Friends(r.into_inner())))
                        }
                        SocialCommand::Block(number) => {
                            let friends = client.block_player(BlockPlayerRequest { number });
                            let friends = friends.await;
                            friends.map(|r| Some(SocialUpdate::Friends(r.into_inner())))
                        }
                        SocialCommand::Unblock(number) => {
                            let friends = client.unblock_player(UnblockPlayerRequest { number });
                            let friends = friends.await;
                            friends.map(|r| Some(SocialUpdate::Friends(r.into_inner())))
                        }
                        SocialCommand::Report(name, report) => {
                            let sent = client.report_player(report).await;
                            sent.map(|_| Some(SocialUpdate::Reported(name)))
                        }
                        SocialCommand::FoundGuild(name) => {
                            let guild = client.found_guild(FoundGuildRequest { name }).await;
                            guild.map(|r| Some(SocialUpdate::Guild(r.into_inner())))
                        }
                        SocialCommand::InviteToGuild(name) => {
                            let request = InviteToGuildRequest { name: name.clone() };
                            let invited = client.invite_to_guild(request).await;
                            invited.map(|_| Some(SocialUpdate::InvitedToGuild(name)))
                        }
                        SocialCommand::AnswerGuild(guild, accept) => {
                            let answer = AnswerGuildRequest { guild, accept };
                            let guild = client.answer_guild(answer).await;
                            guild.map(|r| Some(SocialUpdate::Guild(r.into_inner())))
                        }
                        SocialCommand::LeaveGuild => {
                            let guild = client.leave_guild(LeaveGuildRequest {}).await;
                            guild.map(|r| Some(SocialUpdate::Guild(r.into_inner())))
                        }
                        SocialCommand::RemoveFromGuild(number) => {
                            let request = RemoveFromGuildRequest { number };
                            let guild = client.remove_from_guild(request).await;
                            guild.map(|r| Some(SocialUpdate::Guild(r.into_inner())))
                        }
                        SocialCommand::SetGuildRank(number, rank) => {
                            let rank = rank.into();
                            let request = SetGuildRankRequest { number, rank };
                            let guild = client.set_guild_rank(request).await;
                            guild.map(|r| Some(SocialUpdate::Guild(r.into_inner())))
                        }
                        SocialCommand::ReadBag => {
                            let bag = trader.get_bag(GetBagRequest {}).await;
                            bag.map(|r| Some(SocialUpdate::Bag(r.into_inner())))
                        }
                        SocialCommand::ReadNewspaper(issue) => {
                            let request = GetNewspaperRequest { issue };
                            let paper = reporter().get_newspaper(request).await;
                            paper.map(|r| Some(SocialUpdate::Newspaper(r.into_inner())))
                        }
                        SocialCommand::ReadIncident => {
                            let view = witness().get_incident(GetIncidentRequest {}).await;
                            view.map(|r| Some(SocialUpdate::Incident(r.into_inner())))
                        }
                        SocialCommand::Feast => {
                            let view = witness().feast(FeastRequest {}).await;
                            view.map(|r| Some(SocialUpdate::Feasted(r.into_inner())))
                        }
                        SocialCommand::DoErrand(errand) => {
                            let errand = errand.into();
                            let all = neighbour().do_errand(DoErrandRequest { errand }).await;
                            all.map(|r| Some(SocialUpdate::Errands(r.into_inner())))
                        }
                        SocialCommand::ReadRanking => {
                            let all = judge().get_ranking(GetRankingRequest {}).await;
                            all.map(|r| Some(SocialUpdate::Ranking(r.into_inner())))
                        }
                        SocialCommand::ReadContests => {
                            let all = referee().get_contests(GetContestsRequest {}).await;
                            all.map(|r| Some(SocialUpdate::Contests(r.into_inner())))
                        }
                        SocialCommand::Support(side) => {
                            let all = referee().support(SupportRequest { side }).await;
                            all.map(|r| Some(SocialUpdate::Contests(r.into_inner())))
                        }
                        SocialCommand::Donate(offerings) => {
                            let given = reporter().donate(DonateRequest { offerings }).await;
                            given.map(|r| Some(SocialUpdate::Donated(r.into_inner().this_week)))
                        }
                        SocialCommand::DeclineSpar(battle_id) => {
                            let request = DeclineSparRequest { battle_id };
                            lobby().decline_spar(request).await.map(|_| None)
                        }
                        SocialCommand::ReadMarket => {
                            let market = trader.get_market(GetMarketRequest {}).await;
                            market.map(|r| Some(SocialUpdate::Market(r.into_inner())))
                        }
                        SocialCommand::SellLot(items, price) => {
                            let items = Some(items);
                            let market = trader.sell_lot(SellLotRequest { items, price }).await;
                            if market.is_ok() {
                                let _ = updates.send(SocialUpdate::Listed);
                            }
                            market.map(|r| Some(SocialUpdate::Market(r.into_inner())))
                        }
                        SocialCommand::BuyLot(id) => {
                            let market = trader.buy_lot(BuyLotRequest { id }).await;
                            market.map(|r| Some(SocialUpdate::Market(r.into_inner())))
                        }
                        SocialCommand::TakeLotBack(id) => {
                            let market = trader.take_lot_back(TakeLotBackRequest { id }).await;
                            market.map(|r| Some(SocialUpdate::Market(r.into_inner())))
                        }
                        SocialCommand::Craft(item) => {
                            let bag = trader.craft(CraftRequest { item }).await;
                            bag.map(|r| Some(SocialUpdate::Bag(r.into_inner())))
                        }
                        SocialCommand::AskTrade(name) => {
                            let request = AskTradeRequest { name: name.clone() };
                            let asked = trader.ask_trade(request).await;
                            asked.map(|_| Some(SocialUpdate::AskedTrade(name)))
                        }
                        SocialCommand::AnswerTrade(from, accept) => {
                            let answer = AnswerTradeRequest { from, accept };
                            let trade = trader.answer_trade(answer).await;
                            trade.map(|r| Some(SocialUpdate::Trade(r.into_inner())))
                        }
                        SocialCommand::OfferTrade(items) => {
                            let trade = trader.offer_trade(OfferTradeRequest { items }).await;
                            Ok(Some(match trade {
                                Ok(trade) => SocialUpdate::Offered(trade.into_inner()),
                                Err(e) => SocialUpdate::OfferRefused(reason(&e)),
                            }))
                        }
                        SocialCommand::AgreeTrade(revision) => {
                            let trade = trader.agree_trade(AgreeTradeRequest { revision }).await;
                            trade.map(|r| Some(SocialUpdate::Trade(r.into_inner())))
                        }
                        SocialCommand::CancelTrade => {
                            let trade = trader.cancel_trade(CancelTradeRequest {}).await;
                            trade.map(|r| Some(SocialUpdate::Trade(r.into_inner())))
                        }
                        SocialCommand::LeaveGroup => {
                            let group = client.leave_group(LeaveGroupRequest {}).await;
                            group.map(|group| Some(SocialUpdate::Group(group.into_inner())))
                        }
                    };
                    let update = match answer {
                        Ok(update) => update,
                        Err(e) => Some(SocialUpdate::Refused(reason(&e))),
                    };
                    let refused = matches!(update, Some(SocialUpdate::Refused(_)));
                    if let Some(update) = update {
                        let _ = updates.send(update);
                    }
                    if deals && let Ok(bag) = trader.get_bag(GetBagRequest {}).await {
                        let _ = updates.send(SocialUpdate::Bag(bag.into_inner()));
                    }
                    // Somebody else may have been faster.
                    if deals
                        && refused
                        && let Ok(market) = trader.get_market(GetMarketRequest {}).await
                    {
                        let _ = updates.send(SocialUpdate::Market(market.into_inner()));
                    }
                }
            };
            tokio::select! {
                () = listening => {}
                () = speaking => {}
            }
        });
    });
}

/// Whether there is something to keep an eye on.
fn is_anybody(group: &Group) -> bool {
    !group.members.is_empty() || !group.invitations.is_empty()
}

fn is_dealing(trade: &TradeView) -> bool {
    trade.with.is_some() || !trade.asking.is_empty()
}

/// Why something did not happen, for the player.
fn reason(e: &tonic::Status) -> String {
    match e.code() {
        tonic::Code::Unavailable => "The server does not answer. Try again in a moment.".into(),
        _ => sentence(e.message()),
    }
}

/// The server's reason, as a sentence.
fn sentence(reason: &str) -> String {
    let mut letters = reason.chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string());
    format!("{}{}.", first.unwrap_or_default(), letters.as_str())
}
