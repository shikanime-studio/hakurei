//! TradeService: what players carry, what they give each other, and what they sell.

use std::time::Instant;

use hakurei_content::{ItemKind, LOT_COUNT_MAX, LOT_PRICE_MAX, MARKET_ZONE, find_item, market_fee};
use tonic::{Request, Response, Status};

use crate::bags::{BagStore, Items};
use crate::contests::ContestStore;
use crate::market::{self, MarketError, MarketStore};
use crate::news::this_week;
use crate::social::{SocialServiceImpl, storage_failed};
use crate::trades::{Refusal, TradeError, TradeStore};
use crate::world::social_event::Event;
use crate::world::trade_service_server::TradeService;
use crate::world::{
    AgreeTradeRequest, AnswerTradeRequest, AskTradeRequest, AskTradeResponse, Bag, BagChanged,
    BuyLotRequest, CancelTradeRequest, CraftRequest, Feature, GetBagRequest, GetMarketRequest,
    GetTradeRequest, Lot, LotSold, LotState, MarketView, OfferTradeRequest, OwnLot, SellLotRequest,
    Stack, TakeLotBackRequest, TradeChanged, TradeDeclined, TradeView,
};

#[derive(Clone)]
pub struct TradeServiceImpl {
    /// Who the players are, and how to tell them something.
    pub social: SocialServiceImpl,
    pub bags: BagStore,
    pub trades: TradeStore,
    pub market: MarketStore,
    /// Whose festival has a market.
    pub contests: ContestStore,
}

impl From<TradeError> for Status {
    fn from(e: TradeError) -> Self {
        let refusal = match e {
            TradeError::Database(e) => return storage_failed(e),
            TradeError::Refused(refusal) => refusal,
        };
        match refusal {
            Refusal::NoDatabase => Status::unimplemented("this server has no trades"),
            Refusal::Trading => Status::failed_precondition("finish your other trade first"),
            Refusal::OtherTrading => {
                Status::failed_precondition("they are trading with somebody else")
            }
            Refusal::NotAsked => Status::not_found("they do not ask any more"),
            Refusal::NoTrade => Status::failed_precondition("the trade is over"),
            Refusal::Missing => Status::failed_precondition("somebody has less than they offer"),
            Refusal::Changed => Status::aborted("the offer has changed, look at it again"),
        }
    }
}

impl From<MarketError> for Status {
    fn from(e: MarketError) -> Self {
        use market::Refusal;
        let refusal = match e {
            MarketError::Database(e) => return storage_failed(e),
            MarketError::Refused(refusal) => refusal,
        };
        match refusal {
            Refusal::NoDatabase => Status::unimplemented("this server has no market"),
            Refusal::TooMany => Status::failed_precondition(
                "you sell as many lots as you can, so take one back or wait for a buyer",
            ),
            Refusal::NoItems => Status::failed_precondition("you do not have that many"),
            Refusal::NoMoney => Status::failed_precondition("you do not have enough offerings"),
            Refusal::Gone => Status::aborted("that is not for sale any more"),
        }
    }
}

impl From<market::Lot> for Lot {
    fn from(lot: market::Lot) -> Self {
        // The table holds no more than SellLot accepts.
        let small = |n| u32::try_from(n).unwrap_or(u32::MAX);
        Self {
            id: lot.id as u64,
            items: Some(Stack {
                item: lot.item_id,
                count: small(lot.count),
            }),
            price: small(lot.price),
        }
    }
}

fn stacks(items: Items) -> Vec<Stack> {
    let stack = |(item, count)| Stack { item, count };
    items.into_iter().map(stack).collect()
}

/// Every item once, and only those that exist.
fn offered(stacks: Vec<Stack>) -> Result<Items, Status> {
    let mut items = Items::new();
    for Stack { item, count } in stacks {
        if find_item(&item).is_none() || count == 0 {
            return Err(Status::invalid_argument("there is no such item to offer"));
        }
        if items.insert(item, count).is_some() {
            return Err(Status::invalid_argument("an item is offered twice"));
        }
    }
    Ok(items)
}

impl TradeServiceImpl {
    async fn view(&self, player: i64) -> Result<Response<TradeView>, Status> {
        let view = self.read(player).await.map_err(storage_failed)?;
        Ok(Response::new(view))
    }

    async fn read(&self, player: i64) -> Result<TradeView, sqlx::Error> {
        let accounts = &self.social.accounts;
        let mut view = TradeView::default();
        if let Some(trade) = self.trades.of(player).await? {
            let other = accounts.by_number(&[trade.other.player]).await?.pop();
            view.with = other.map(|(_, other)| other.into());
            view.revision = trade.revision as u64;
            view.own = stacks(trade.own.items);
            view.theirs = stacks(trade.other.items);
            view.agreed = trade.own.agreed;
            view.they_agreed = trade.other.agreed;
        }
        let mut asking = self.trades.asking(player).await?;
        let blocked = self.social.blocks.blocked_by(player).await?;
        asking.retain(|host| !blocked.contains(host));
        let asking = accounts.by_number(&asking).await?;
        view.asking = asking
            .into_iter()
            .map(|(_, player)| player.into())
            .collect();
        Ok(view)
    }

    async fn read_market(&self, player: i64) -> Result<Response<MarketView>, Status> {
        let lots = self.market.open(player).await.map_err(storage_failed)?;
        let own = self.market.own(player).await.map_err(storage_failed)?;
        let own = own.into_iter().map(|own| OwnLot {
            state: match (own.sold, own.expired) {
                (true, _) => LotState::Sold,
                (false, true) => LotState::Expired,
                (false, false) => LotState::Waiting,
            }
            .into(),
            lot: Some(own.lot.into()),
        });
        Ok(Response::new(MarketView {
            lots: lots.into_iter().map(Lot::from).collect(),
            own: own.collect(),
        }))
    }

    /// Whether the player may sell and buy, here and now.
    /// The market is in the village, and where a side holds its festival.
    async fn at_market(&self, subject: &str, player: i64) -> Result<(), Status> {
        let social = &self.social;
        social.features.require(Feature::Market, subject).await?;
        social.patience.spend(player, Instant::now())?;
        let here = social.locations.load(subject).await;
        let here = here.map_err(storage_failed)?.spot.zone.id;
        let festival = self.contests.leader(this_week(), here).await;
        if festival.map_err(storage_failed)?.is_some()
            && social
                .features
                .is_on(Feature::FactionContests, subject)
                .await
        {
            return Ok(());
        }
        self.social
            .require_zone(subject, MARKET_ZONE, "the market is")
            .await
    }

    async fn trade_changed(&self, players: [i64; 2]) {
        let changed = Event::TradeChanged(TradeChanged {});
        self.social.tell(players.to_vec(), changed).await;
    }
}

#[async_trait::async_trait]
impl TradeService for TradeServiceImpl {
    async fn get_bag(&self, request: Request<GetBagRequest>) -> Result<Response<Bag>, Status> {
        let (subject, _) = self.social.caller(&request).await?;
        let items = self.bags.load(&subject).await.map_err(storage_failed)?;
        Ok(Response::new(Bag {
            items: stacks(items),
        }))
    }

    async fn craft(&self, request: Request<CraftRequest>) -> Result<Response<Bag>, Status> {
        let (subject, _) = self.social.caller(&request).await?;
        self.social
            .features
            .require(Feature::Crafting, &subject)
            .await?;
        let item = find_item(&request.get_ref().item)
            .filter(|item| matches!(item.kind, ItemKind::Craft { .. }))
            .ok_or_else(|| Status::invalid_argument("nobody can make that"))?;
        let what = format!("{} is made", item.name);
        self.social.require_zone(&subject, item.zone, &what).await?;
        if !self
            .bags
            .craft(&subject, item)
            .await
            .map_err(storage_failed)?
        {
            return Err(Status::failed_precondition("you lack materials for that"));
        }
        self.get_bag(request.map(|_| GetBagRequest {})).await
    }

    async fn get_trade(
        &self,
        request: Request<GetTradeRequest>,
    ) -> Result<Response<TradeView>, Status> {
        let (_, player) = self.social.caller(&request).await?;
        self.view(player.number).await
    }

    async fn ask_trade(
        &self,
        request: Request<AskTradeRequest>,
    ) -> Result<Response<AskTradeResponse>, Status> {
        let (subject, player) = self.social.caller(&request).await?;
        self.social
            .features
            .require(Feature::Trading, &subject)
            .await?;
        self.social.patience.spend(player.number, Instant::now())?;
        let guest = self
            .social
            .present(request.into_inner().name.trim())
            .await?;
        if guest.number == player.number {
            return Err(Status::invalid_argument("you cannot trade with yourself"));
        }
        if !self.social.reaches(&player, &guest).await? {
            return Ok(Response::new(AskTradeResponse {}));
        }
        self.trades.ask(player.number, guest.number).await?;
        let changed = Event::TradeChanged(TradeChanged {});
        self.social.tell(vec![guest.number], changed).await;
        Ok(Response::new(AskTradeResponse {}))
    }

    async fn answer_trade(
        &self,
        request: Request<AnswerTradeRequest>,
    ) -> Result<Response<TradeView>, Status> {
        let (subject, player) = self.social.caller(&request).await?;
        let AnswerTradeRequest { from, accept } = request.into_inner();
        let (host, guest) = (from as i64, player.number);
        if accept {
            self.social
                .features
                .require(Feature::Trading, &subject)
                .await?;
            self.trades.accept(host, guest).await?;
            self.trade_changed([host, guest]).await;
        } else if self.trades.decline(host, guest).await? {
            let by = Some(player.into());
            let declined = Event::TradeDeclined(TradeDeclined { by });
            self.social.tell(vec![host], declined).await;
        }
        self.view(guest).await
    }

    async fn offer_trade(
        &self,
        request: Request<OfferTradeRequest>,
    ) -> Result<Response<TradeView>, Status> {
        let (subject, player) = self.social.caller(&request).await?;
        self.social
            .features
            .require(Feature::Trading, &subject)
            .await?;
        let items = offered(request.into_inner().items)?;
        let other = self.trades.offer(player.number, items).await?;
        self.trade_changed([player.number, other]).await;
        self.view(player.number).await
    }

    async fn agree_trade(
        &self,
        request: Request<AgreeTradeRequest>,
    ) -> Result<Response<TradeView>, Status> {
        let (subject, player) = self.social.caller(&request).await?;
        self.social
            .features
            .require(Feature::Trading, &subject)
            .await?;
        let revision = request.into_inner().revision as i64;
        let (other, over) = self.trades.agree(player.number, revision).await?;
        if over {
            let changed = Event::BagChanged(BagChanged {});
            self.social.tell(vec![player.number, other], changed).await;
        }
        self.trade_changed([player.number, other]).await;
        self.view(player.number).await
    }

    async fn cancel_trade(
        &self,
        request: Request<CancelTradeRequest>,
    ) -> Result<Response<TradeView>, Status> {
        let (_, player) = self.social.caller(&request).await?;
        let other = self.trades.cancel(player.number).await?;
        self.trade_changed([player.number, other]).await;
        self.view(player.number).await
    }

    async fn get_market(
        &self,
        request: Request<GetMarketRequest>,
    ) -> Result<Response<MarketView>, Status> {
        let (_, player) = self.social.caller(&request).await?;
        self.read_market(player.number).await
    }

    async fn sell_lot(
        &self,
        request: Request<SellLotRequest>,
    ) -> Result<Response<MarketView>, Status> {
        let (subject, player) = self.social.caller(&request).await?;
        self.at_market(&subject, player.number).await?;
        let SellLotRequest { items, price } = request.into_inner();
        let Stack { item, count } = items.unwrap_or_default();
        let item = find_item(&item)
            .filter(|item| item.kind != ItemKind::Money)
            .ok_or_else(|| Status::invalid_argument("nobody can sell that"))?;
        if !(1..=LOT_COUNT_MAX).contains(&count) {
            let why = format!("a lot has 1 to {LOT_COUNT_MAX} pieces");
            return Err(Status::invalid_argument(why));
        }
        // The seller always gets something.
        if price <= market_fee(price) || price > LOT_PRICE_MAX {
            let why = format!("a price is 2 to {LOT_PRICE_MAX} offerings");
            return Err(Status::invalid_argument(why));
        }
        let sold = self.market.sell(player.number, item.id, count, price);
        sold.await?;
        self.read_market(player.number).await
    }

    async fn buy_lot(
        &self,
        request: Request<BuyLotRequest>,
    ) -> Result<Response<MarketView>, Status> {
        let (subject, player) = self.social.caller(&request).await?;
        self.at_market(&subject, player.number).await?;
        let id = request.into_inner().id as i64;
        let sale = self.market.buy(player.number, id).await?;
        let lot = Some(sale.lot.into());
        let sold = Event::LotSold(LotSold { lot });
        self.social.tell(vec![sale.seller], sold).await;
        let changed = Event::BagChanged(BagChanged {});
        self.social.tell(vec![sale.seller], changed).await;
        self.read_market(player.number).await
    }

    async fn take_lot_back(
        &self,
        request: Request<TakeLotBackRequest>,
    ) -> Result<Response<MarketView>, Status> {
        let (_, player) = self.social.caller(&request).await?;
        let id = request.into_inner().id as i64;
        self.market.take_back(player.number, id).await?;
        self.read_market(player.number).await
    }
}
